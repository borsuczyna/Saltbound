// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/Water.ts
//
//! Shallow water and surf of the simulated square.
//!
//! The solver (shaders/sim/water) is Stelling & Duinmeijer's staggered scheme: momentum conserving
//! upwind advection and upwinded face depths, which carries bores, run-up and drying without special
//! cases. Its rim follows the open sea of `longwaves` (the same `seaAt` displaces the FFT ocean
//! outside), so swell runs in from the horizon, shoals on the shelf, breaks and runs up the beach.
//! The surf passes (shaders/sim/surf) then rebuild the faces of the breakers that the grid smears
//! over a cell or two, and make the foam, the rollers and the flow that everything drawn reads.
//!
//! Per frame: prepare (new bed, solids, ground water), then per substep momentum and continuity,
//! then damp, compose, spread, faces, foam, raft and the mips of the drawn surface.

pub mod longwaves;
mod sea;
mod timing;

use ash::vk;

use self::longwaves::LongWaves;
pub use self::sea::SeaInput;
use self::timing::{plan_steps, DriftClock, Steps};
use super::big_wave::BigWave;
use super::dispatch::{push_full, Dispatcher};
use super::images::{pair, GridSizes, SURFACE_MIPS};
use super::params::{bits, SimParams, WaterStep, SWELL_DRAWN};
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

const GRAVITY: f32 = 9.81;
/// Still water level of the sea (m).
pub const SEA_LEVEL: f32 = 0.0;
/// Depth of the open sea beyond the shelf (m), where the swell outside the square comes from.
const FAR_DEPTH: f32 = 15.0;
/// Width of the relaxation zone along the rim (m): the rim follows the open sea there and swallows
/// waves running out, so nothing reflects back from the edge.
const RIM_WIDTH: f32 = 8.0;
/// Rate (1/s) at which the outermost cells of the rim follow the sea at full boundary drive.
const RIM_RATE: f32 = 14.0;
/// During the first frames time runs this much faster, so the swell has crossed the square soon.
const SPIN_UP_SPEED: f32 = 3.0;
const SPIN_UP_FRAMES: u32 = 240;
/// Pairs that every frame swaps once: their state after the frame is in the other slot.
pub const FRAME_SWAPS: u32 = pair::DAMP | pair::ZONE | pair::ROLLER | pair::FOAM | pair::DRIFT;

struct Pipelines {
	prepare: vk::Pipeline,
	momentum: vk::Pipeline,
	continuity: vk::Pipeline,
	damp: vk::Pipeline,
	compose: vk::Pipeline,
	spread: vk::Pipeline,
	faces: vk::Pipeline,
	foam: vk::Pipeline,
	raft: vk::Pipeline,
	reduce: vk::Pipeline,
}

impl Pipelines {
	fn all(&self) -> [vk::Pipeline; 10] {
		[
			self.prepare,
			self.momentum,
			self.continuity,
			self.damp,
			self.compose,
			self.spread,
			self.faces,
			self.foam,
			self.raft,
			self.reduce,
		]
	}
}

pub struct Water {
	pipelines: Pipelines,
	sizes: GridSizes,
	/// Metres per water cell.
	dx: f32,
	waves: LongWaves,
	big_wave: BigWave,
	/// Solver time (s), in double precision: the swell phases are formed from it on the CPU.
	time: f64,
	drift: DriftClock,
	/// Blend weight of drift phase B this frame, for the renderer.
	drift_mix: f32,
	/// Deepest water and fastest deep flow (m, m/s) as the GPU last measured them.
	measured_deepest: f32,
	measured_fastest: f32,
	/// Substeps of the frame being recorded.
	steps: Steps,
	/// The next frame starts the water anew at the sea level.
	needs_reset: bool,
	frames: u32,
}

impl Water {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors, sizes: GridSizes, domain_size: f32) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		let pipelines = Pipelines {
			prepare: make("water_prepare.comp"),
			momentum: make("water_momentum.comp"),
			continuity: make("water_continuity.comp"),
			damp: make("surf_damp.comp"),
			compose: make("surf_compose.comp"),
			spread: make("surf_spread.comp"),
			faces: make("surf_faces.comp"),
			foam: make("surf_foam.comp"),
			raft: make("surf_raft.comp"),
			reduce: make("surf_reduce.comp"),
		};
		let shelf = crate::world::seabed::SHELF_DEPTH as f64;
		Self {
			pipelines,
			sizes,
			dx: domain_size / sizes.water as f32,
			waves: LongWaves::new(Default::default(), shelf),
			big_wave: BigWave::default(),
			time: 0.0,
			drift: DriftClock::default(),
			drift_mix: 0.0,
			measured_deepest: 0.0,
			measured_fastest: 0.0,
			steps: Steps { count: 1, dt: 0.0 },
			needs_reset: true,
			frames: 0,
		}
	}

	pub fn dx(&self) -> f32 {
		self.dx
	}

	pub fn drift_mix(&self) -> f32 {
		self.drift_mix
	}

	/// Starts the water anew at the sea level (after the island was replaced).
	pub fn reset(&mut self) {
		self.needs_reset = true;
	}

	/// Takes in the deepest water and the fastest deep flow that the prepare pass measured
	/// (counters 4 and 5, the bits of positive floats).
	pub fn observe(&mut self, counters: &[u32]) {
		let read = |index: usize| counters.get(index).map(|&v| f32::from_bits(v)).filter(|v| v.is_finite()).unwrap_or(0.0);
		self.measured_deepest = read(4);
		self.measured_fastest = read(5);
	}

	/// Sends one big solitary wave of `height` metres that takes `duration` seconds to pass a point.
	pub fn send_big_wave(&mut self, height: f32, duration: f32) {
		let heading = self.waves.swell().direction;
		let half = 0.5 * self.dx * self.sizes.water as f32;
		let edge = half * (heading.cos().abs() + heading.sin().abs()) as f32;
		let shelf = crate::world::seabed::SHELF_DEPTH;
		self.big_wave = BigWave::launch(self.time, height, duration, shelf, edge);
	}

	pub fn big_wave_in_flight(&self) -> bool {
		self.big_wave.in_flight()
	}

	/// The deepest water this frame's step has to make room for: the sea's with its highest crests
	/// at the rim (and the big wave's, which Green's law raises on the shelf), or deeper where a
	/// flood stands, as the GPU measured it a frame or a few ago.
	fn deepest_ahead(&self) -> f32 {
		let swell = self.waves.swell().height as f32;
		let sea = crate::world::seabed::SHELF_DEPTH + SEA_LEVEL + 0.9 * swell + 0.3 + 1.3 * self.big_wave.height();
		sea.max(1.08 * self.measured_deepest)
	}

	/// Plans this frame's substeps and fills the water and swell parameters of `params`.
	pub fn plan(&mut self, frame_dt: f32, sea: &SeaInput, params: &mut SimParams) {
		let settings = &sea.settings;
		self.waves.set(sea.swell());
		self.big_wave.expire(self.time);

		let spin_up = if self.frames < SPIN_UP_FRAMES { SPIN_UP_SPEED } else { 1.0 };
		let frame_dt = frame_dt * spin_up;
		self.steps = plan_steps(frame_dt, self.dx, self.deepest_ahead(), self.measured_fastest);
		let drift = self.drift.advance(frame_dt, self.needs_reset);
		self.drift_mix = drift.mix;

		let dt = self.steps.dt;
		let rim_rate = RIM_RATE * settings.boundary_strength.max(0.0);
		for s in 0..self.steps.count {
			let time = self.time + (dt as f64) * (s + 1) as f64;
			params.water[s] = WaterStep {
				a: [dt, self.dx, (time % 3600.0) as f32, frame_dt],
				b: [SEA_LEVEL, GRAVITY, settings.manning_roughness, settings.short_wave_damping],
				c: [RIM_WIDTH, rim_rate, settings.foam_gain, settings.foam_life],
				d: [drift.reset as f32, self.needs_reset as u32 as f32, drift.cycle, settings.ground_exchange],
			};
			params.swell[s] = self.stage(time);
		}
		// The sea at the end of the frame, which is the moment drawn.
		let end = self.time + (dt as f64) * self.steps.count as f64;
		params.swell[SWELL_DRAWN] = self.stage(end);
	}

	fn stage(&self, time: f64) -> super::params::SwellStage {
		let mut stage = self.waves.stage(time, 1.0, FAR_DEPTH);
		stage.big = self.big_wave.stage(time);
		stage
	}

	/// Records the passes planned by `plan`. `parity` is the mask of the ping-pong pairs; after the
	/// frame it is `parity ^ FRAME_SWAPS` (the water state swaps twice per substep).
	pub fn record(&mut self, dispatcher: &Dispatcher, variant: usize, parity: &mut u32, mark: &mut dyn FnMut(&'static str)) {
		let n = self.sizes.water;
		let cells = [n / 8, n / 8, 1];
		let front_block = self.sizes.front_block as f32;
		let raft_block = self.sizes.raft_block as f32;
		let constants = |step: usize, mip: u32, parity: u32| {
			push_full([front_block, raft_block, mip as f32, 0.0], [0.0; 4], [0.0; 4], [0.0, 0.0, step as f32, bits(parity)])
		};
		let pipelines = &self.pipelines;

		dispatcher.compute_default(pipelines.prepare, variant, &constants(0, 0, *parity), cells);
		mark("water/prepare");
		for step in 0..self.steps.count {
			dispatcher.compute_default(pipelines.momentum, variant, &constants(step, 0, *parity), cells);
			*parity ^= pair::WATER;
			dispatcher.compute_default(pipelines.continuity, variant, &constants(step, 0, *parity), cells);
			*parity ^= pair::WATER;
		}
		mark("water/substeps");

		dispatcher.compute_default(pipelines.damp, variant, &constants(0, 0, *parity), cells);
		*parity ^= pair::DAMP;
		mark("water/surface/damp");
		dispatcher.compute_default(pipelines.compose, variant, &constants(0, 0, *parity), cells);
		mark("water/surface/compose");
		let blocks = self.sizes.front_blocks().div_ceil(8);
		dispatcher.compute_default(pipelines.spread, variant, &constants(0, 0, *parity), [blocks, blocks, 1]);
		*parity ^= pair::ZONE | pair::ROLLER;
		mark("water/surface/spread");
		// The faces, the slopes and the first mip; the further mips after the foam.
		dispatcher.compute_default(pipelines.faces, variant, &constants(0, 0, *parity), cells);
		mark("water/surface/faces");
		// Break over the face just reconstructed, before the next step advects the foam away.
		dispatcher.compute_default(pipelines.foam, variant, &constants(0, 0, *parity), cells);
		*parity ^= pair::FOAM | pair::DRIFT;
		mark("water/surface/foam");
		// The raft velocity from this frame's flow, for the drift of the next one.
		let rafts = self.sizes.raft_blocks().div_ceil(8);
		dispatcher.compute_default(pipelines.raft, variant, &constants(0, 0, *parity), [rafts, rafts, 1]);
		mark("water/surface/raft");
		for mip in 2..SURFACE_MIPS {
			let side = (n >> mip).max(1).div_ceil(8);
			dispatcher.compute_default(pipelines.reduce, variant, &constants(0, mip, *parity), [side, side, 1]);
		}
		mark("water/surface/mips");

		self.time += self.steps.dt as f64 * self.steps.count as f64;
		self.needs_reset = false;
		self.frames = self.frames.saturating_add(1);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in self.pipelines.all() {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
