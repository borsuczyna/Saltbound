// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/Water.ts (step: time step and drift clock)
//
//! How many substeps a frame takes and how long they are, and the clock of the foam drift.
//!
//! The time step follows the cell size: the fastest gravity wave, sqrt(g h) in the deepest water, may
//! cross at most 0.62 of a cell per step (the forward-backward scheme holds up to 1 / sqrt(2)), and the
//! fastest deep flow at most 0.3 of a cell. Like engines do, the step follows the water: where it
//! stands deeper or flows faster it takes more and shorter steps; past MAX_WATER_STEPS time runs slower
//! for a moment rather than the solver blowing up.

use crate::sim::params::MAX_WATER_STEPS;

const GRAVITY: f32 = 9.81;
/// Cells per step that deep water may cross, FLOW_COURANT_DEEP in water_solver.glsl.
const FLOW_COURANT_DEEP: f32 = 0.3;
/// Courant number of the gravity waves the step is made for (with 1.6 m/s of current on top).
const WAVE_COURANT: f32 = 0.62;
/// Seconds between resets of one drift phase; the two phases are half a period apart. Even as a raft
/// the pattern in the backwash is drawn out by about 2 : 1 per second: with 2.4 s under 1 % of the
/// foam in the swash shows more than 5 : 1.
const DRIFT_PERIOD: f64 = 2.4;

/// The substeps of one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
	pub count: usize,
	pub dt: f32,
}

/// Substeps for a frame of `frame_dt` seconds on cells of `dx` metres, with room for water `deepest`
/// metres deep and a deep flow of `fastest` m/s.
pub fn plan_steps(frame_dt: f32, dx: f32, deepest: f32, fastest: f32) -> Steps {
	let wave = WAVE_COURANT * dx / ((GRAVITY * deepest.max(0.0)).sqrt() + 1.6);
	let flow = FLOW_COURANT_DEEP * dx / (1.1 * fastest).max(1.0e-3);
	let dt_max = wave.min(flow);
	let count = ((frame_dt / dt_max).ceil() as usize).clamp(1, MAX_WATER_STEPS);
	Steps { count, dt: (frame_dt / count as f32).min(dt_max) }
}

/// Two drift phases half a period apart: each carries the foam pattern for one period and is then
/// reset to where the water is now, while the other one is shown (swash foam drift).
#[derive(Clone, Copy, Default)]
pub struct DriftClock {
	clock: f64,
}

/// What the foam pass and the renderer need of the drift clock this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriftFrame {
	/// Bit 1: phase A starts anew, bit 2: phase B (3 = both, after a reset).
	pub reset: u32,
	/// Count of whole drift periods, which seeds the pattern of the fresh phase.
	pub cycle: f32,
	/// Blend weight of phase B: zero where phase A was just reset, one where B was.
	pub mix: f32,
}

impl DriftClock {
	pub fn advance(&mut self, frame_dt: f32, reset: bool) -> DriftFrame {
		let half = DRIFT_PERIOD / 2.0;
		let before = (self.clock / half).floor() as i64;
		self.clock += frame_dt as f64;
		let now = (self.clock / half).floor() as i64;
		let reset_bits = if reset {
			3
		} else if now != before {
			if now % 2 == 0 { 1 } else { 2 }
		} else {
			0
		};
		// Phase A resets at even half periods; its weight is zero there.
		let phase = (self.clock % DRIFT_PERIOD) / DRIFT_PERIOD;
		DriftFrame { reset: reset_bits, cycle: (now / 2) as f32, mix: (1.0 - 2.0 * phase).abs() as f32 }
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn steps_follow_the_cell_size() {
		// 7.8 cm cells and 4.5 m of water: about 5.9 ms per step, three for a 60 Hz frame.
		let fine = plan_steps(1.0 / 60.0, 0.078, 4.5, 0.0);
		assert_eq!(fine.count, 3);
		assert!(fine.dt * fine.count as f32 <= 1.0 / 60.0 + 1.0e-6);
		let coarse = plan_steps(1.0 / 60.0, 0.208, 4.5, 0.0);
		assert!(coarse.count < fine.count);
	}

	#[test]
	fn steps_are_capped_and_time_slows_down() {
		let flood = plan_steps(0.05, 0.078, 60.0, 8.0);
		assert_eq!(flood.count, MAX_WATER_STEPS);
		assert!(flood.dt * (MAX_WATER_STEPS as f32) < 0.05);
	}

	#[test]
	fn drift_phases_alternate() {
		let mut clock = DriftClock::default();
		assert_eq!(clock.advance(0.01, true).reset, 3);
		let mut seen = Vec::new();
		for _ in 0..400 {
			let frame = clock.advance(0.01, false);
			if frame.reset != 0 {
				seen.push(frame.reset);
			}
		}
		assert_eq!(seen, vec![2, 1, 2]);
	}
}
