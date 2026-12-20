// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/app/controls/Steps.ts (plant, stepLength)
//
//! Feet: prints at a real step length, alternating left and right along the way the visitor walks.
//! Everything hangs on the distance covered, so it stays in step at any speed and frame rate. The
//! prints are operations of the sand tools (`sand_grid::tools::FootStamp`): they press into the main
//! grid and the fine relief alike, and the sand they push aside is kept.

use glam::{Vec2, Vec3};

use crate::sim::sand_grid::tools::FootStamp;

/// Length of a foot (m).
const FOOT: f32 = 0.27;
/// Feet point outwards by this much (rad).
const TOE_OUT: f32 = 0.11;
/// A jump in position larger than this (m) in one frame is a teleport, not a step.
const TELEPORT_DISTANCE: f32 = 1.5;
/// Feet leave no print in water deeper than this (m): the wash takes it at once.
const WADING: f32 = 0.04;

/// Where the feet are in this frame and whether they can print (`Footing::prints`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Footing {
	pub feet: Vec3,
	/// On the ground and walking: neither flying, swimming nor in the air.
	pub walking: bool,
	/// Standing on a stone, which takes no print.
	pub on_stone: bool,
	/// Water over the sand at the feet (m).
	pub water_depth: f32,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
	let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// Step length of an adult at a given speed in m/s: 0.72 m at a stroll, 1.5 m at a run.
pub fn step_length(speed: f32) -> f32 {
	(0.72 * (speed / 1.4).powf(0.65)).clamp(0.26, 1.65)
}

pub struct FootstepTracker {
	previous: Option<Vec3>,
	/// Part of the current step done, 0..1.
	phase: f32,
	/// Foot that comes down next: -1 left, 1 right.
	next: f32,
	/// Smoothed ground speed (m/s).
	speed: f32,
}

impl Default for FootstepTracker {
	fn default() -> Self {
		Self { previous: None, phase: 0.5, next: 1.0, speed: 0.0 }
	}
}

impl FootstepTracker {
	pub fn reset(&mut self) {
		*self = Self::default();
	}

	/// Advances the gait by one frame and returns the prints placed during it.
	pub fn update(&mut self, footing: &Footing, dt: f32) -> Vec<FootStamp> {
		let mut prints = Vec::new();
		let feet = footing.feet;
		let previous = self.previous.replace(feet);
		let Some(previous) = previous.filter(|_| footing.walking) else {
			self.phase = 0.5;
			return prints;
		};
		let way = Vec2::new(feet.x - previous.x, feet.z - previous.z);
		let strode = way.length();
		if strode > TELEPORT_DISTANCE || strode < 1e-5 {
			return prints;
		}
		let speed = strode / dt.max(1e-4);
		self.speed += (speed - self.speed) * (1.0 - (-8.0 * dt).exp());
		// Wading shortens the stride.
		let stride = step_length(self.speed.max(0.25)) * (1.0 - 0.25 * smoothstep(0.2, 1.0, footing.water_depth));
		self.phase += strode / stride;
		if self.phase < 1.0 {
			return prints;
		}
		self.phase %= 1.0;
		let heading = way / strode;
		if let Some(print) = self.plant(footing, heading, 0.28 * stride, 1.0, 1.0) {
			prints.push(print);
		}
		prints
	}

	/// One foot comes down `ahead` metres in front of the body.
	fn plant(&mut self, footing: &Footing, heading: Vec2, ahead: f32, weight: f32, press: f32) -> Option<FootStamp> {
		let foot = self.next;
		self.next = -foot;
		let run = smoothstep(1.5, 4.5, self.speed);
		let width = 0.07 - 0.035 * run;
		let path = heading.y.atan2(heading.x);
		let side = path + foot * std::f32::consts::FRAC_PI_2;
		let at = Vec2::new(footing.feet.x, footing.feet.z) + heading * ahead + Vec2::from_angle(side) * width;
		if footing.on_stone || footing.water_depth >= WADING {
			return None;
		}
		Some(FootStamp {
			at,
			angle: path + foot * TOE_OUT,
			size: FOOT,
			depth: (0.013 + 0.008 * run) * (0.6 + 0.4 * weight) * press,
			left: foot < 0.0,
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn prints_alternate_at_the_step_length() {
		let mut tracker = FootstepTracker::default();
		let dt = 1.0 / 60.0;
		let mut prints = Vec::new();
		for frame in 0..600 {
			let feet = Vec3::new(1.4 * dt * frame as f32, 0.0, 0.0);
			let footing = Footing { feet, walking: true, on_stone: false, water_depth: 0.0 };
			prints.extend(tracker.update(&footing, dt));
		}
		assert!(prints.len() > 10);
		for pair in prints.windows(2) {
			assert_ne!(pair[0].left, pair[1].left);
			let gap = pair[1].at.x - pair[0].at.x;
			assert!((gap - step_length(1.4)).abs() < 0.05, "gap {gap}");
		}
	}
}
