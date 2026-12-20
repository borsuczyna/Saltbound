//! Per-frame ordering of the simulation passes and ping-pong parity bookkeeping.

use ash::vk;

use super::dispatch::{push, Dispatcher};
use super::images::GridSizes;
use super::params::{record_params, SimParams};
use super::sand::footsteps::{Footing, FootstepTracker};
use super::sand::pour::SandPour;
use super::sand::{SandFrame, SandResources, SandSystem};
use super::sand_grid::tools::SandMound;
use super::sand_grid::{self, SandGrid};
use super::sand_relief::resources::ReliefResources;
use super::sand_relief::SandRelief;
use super::tools::ToolCommand;
use super::water::{self, SeaInput, Water};
use crate::config::SimSettings;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Buffer, VulkanContext};

struct Pipelines {
	caustics: vk::Pipeline,
	readback_pack: vk::Pipeline,
}

/// Which half of every ping-pong pair is currently the "source".
#[derive(Clone, Copy, Default)]
pub struct Parity {
	/// One bit per pair of the simulation core (`sim::images::pair`).
	pub sim: u32,
}

impl Parity {
	/// The descriptor set every pass binds.
	pub fn variant(&self) -> usize {
		GlobalDescriptors::variant()
	}
}

/// What the visitor and the bodies do to the sand in this frame, besides the tool.
#[derive(Clone, Copy, Default)]
pub struct SandPlan<'a> {
	/// The feet: prints in the sand.
	pub footing: Footing,
	/// Heaps laid down and hollows taken out (craters).
	pub mounds: &'a [SandMound],
	/// The rocks are on in this frame (`G.rock.w`): the body maps draw them.
	pub rocks: bool,
}

/// GPU resources the sand stages record with.
pub struct SandScene<'a> {
	pub resources: &'a SandResources,
	pub relief: &'a ReliefResources,
	/// Sand set flying this frame (debug pour, craters).
	pub launches: &'a [SandPour],
}

pub struct Simulation {
	pipelines: Pipelines,
	pub sand: SandSystem,
	/// The main sand grid over the whole domain.
	pub sand_grid: SandGrid,
	/// The fine relief around the visitor.
	pub relief: SandRelief,
	footsteps: FootstepTracker,
	pub water: Water,
	pub parity: Parity,
	pub settings: SimSettings,
	sizes: GridSizes,
	/// This frame's parameters of the simulation core (binding 150).
	params: Box<SimParams>,
	frames_recorded: u32,
}

impl Simulation {
	pub fn new(
		context: &VulkanContext,
		descriptors: &GlobalDescriptors,
		settings: SimSettings,
		sizes: GridSizes,
		domain_size: f32,
	) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		let pipelines = Pipelines {
			caustics: make("caustics.comp"),
			readback_pack: make("sim_readback_pack.comp"),
		};
		Self {
			pipelines,
			sand: SandSystem::new(context, descriptors),
			sand_grid: SandGrid::new(context, descriptors, sizes, domain_size),
			relief: SandRelief::new(context, descriptors, sizes.sand, domain_size),
			footsteps: FootstepTracker::default(),
			water: Water::new(context, descriptors, sizes, domain_size),
			parity: Parity::default(),
			settings,
			sizes,
			params: Box::new(bytemuck::Zeroable::zeroed()),
			frames_recorded: 0,
		}
	}

	/// Parity mask of the simulation core once this frame's passes have run: what everything drawn
	/// after the simulation reads (`G.simGrid.w`).
	pub fn drawn_parity(&self) -> u32 {
		self.parity.sim ^ water::FRAME_SWAPS ^ sand_grid::FRAME_SWAPS
	}

	/// `G.simGrid`: water cells per side, metres per water cell, drift blend, parity after the frame.
	pub fn grid_globals(&self) -> [f32; 4] {
		[self.sizes.water as f32, self.water.dx(), self.water.drift_mix(), f32::from_bits(self.drawn_parity())]
	}

	/// Takes in what the GPU measured in a frame that has finished (the counter buffer).
	pub fn observe(&mut self, counters: &[u32]) {
		self.water.observe(counters);
	}

	/// Plans the frame: the water's substeps, the window of the fine relief, the sand's tools,
	/// prints and movers, and all parameters of the simulation core. Call before the globals are
	/// written: the drift blend and the relief window go there.
	pub fn plan(&mut self, frame_dt: f32, environment: &crate::environment::Environment, tool: &ToolCommand, sand: &SandPlan) {
		let sea = SeaInput::new(self.settings, environment);
		self.water.plan(frame_dt, &sea, &mut self.params);
		let feet = sand.footing.feet;
		self.relief.follow(glam::Vec2::new(feet.x, feet.z));
		self.relief.scroll();
		// Grabbing is the sand in hand (src/sim/sand/clump.rs); every other tool, the prints and the
		// heaps are operations of the main grid and the fine relief alike.
		let tools = &mut self.sand_grid.tools;
		tools.brush(tool);
		for print in self.footsteps.update(&sand.footing, frame_dt) {
			tools.stamp(&print);
		}
		for mound in sand.mounds {
			tools.mound(mound);
		}
		let settings = self.settings;
		let window = &self.relief.window;
		let (centre, mapped) = (window.centre(), window.mapped);
		let settle = self.sand_grid.settling();
		let bodies = self.sand_grid.plan(frame_dt, &settings, water::SEA_LEVEL, centre, mapped, sand.rocks, &mut self.params);
		let dt = self.params.sand.a[3];
		self.relief.plan(dt, settle, bodies, self.sand_grid.body_changes(), &mut self.params);
	}

	/// `G.detail`: centre and size of the fine relief.
	pub fn relief_globals(&self) -> [f32; 4] {
		self.relief.window.globals()
	}

	/// Takes in new poses of rocks (all of them, or the ones that moved).
	pub fn observe_rocks(&mut self, instances: &[crate::world::rocks::RockInstance]) {
		self.sand_grid.observe_rocks(instances);
	}

	/// Records every simulation pass for this frame.
	/// `mark` is called after each stage with its name (used by the GPU profiler).
	pub fn record(
		&mut self,
		dispatcher: &Dispatcher,
		frame_dt: f32,
		tool: &ToolCommand,
		sand_scene: &SandScene,
		params_buffer: &Buffer,
		tiles_buffer: &Buffer,
		mark: &mut dyn FnMut(&'static str),
	) {
		let pipelines = &self.pipelines;
		record_params(dispatcher, params_buffer, &self.params);
		let expected = self.drawn_parity();

		self.water.record(dispatcher, self.parity.variant(), &mut self.parity.sim, mark);
		// The sand moves after the water: the bed load of this frame's flow, the ground water it
		// soaks into, and the seepage the water takes in on its next step. Sand the fine relief cut
		// last step arrives in transit; the half written in this step starts empty.
		self.relief.record_transit_clear(dispatcher, sand_scene.relief);
		mark("sand/relief_transit");
		self.sand_grid.record(dispatcher, self.parity.variant(), &mut self.parity.sim, tiles_buffer, mark);
		debug_assert_eq!(self.parity.sim, expected, "the frame swapped other pairs than drawn_parity predicts");
		self.frames_recorded += 1;

		// Held sand and grains work on the main grid of this step; their changes reach the fine
		// relief, which refines last, as the hand-over of its tiles.
		let sand_frame = SandFrame {
			dispatcher,
			variant: self.parity.variant(),
			frame_dt,
			tool,
			resources: sand_scene.resources,
			launches: sand_scene.launches,
		};
		self.sand.record(&sand_frame, mark);
		self.relief.record(dispatcher, self.parity.variant(), self.parity.sim, sand_scene.relief, mark);
		self.sand.record_fields(&sand_frame, mark);

		// Caustics are refreshed at half rate; the pattern changes smoothly enough.
		if self.frames_recorded % 2 == 0 {
			let side = self.sizes.water.div_ceil(8);
			dispatcher.compute_default(pipelines.caustics, self.parity.variant(), &push([0.0; 4], [0.0; 4]), [side, side, 1]);
		}
		mark("caustics");
	}

	/// Packs the sand and the water around the player for the CPU readback (RGBA32_WINDOW_SAND and
	/// RGBA32_WINDOW_WATER), on the sand grid from `origin` (sand cells). Records after everything
	/// that changes the sand or the water this frame.
	pub fn record_window(&self, dispatcher: &Dispatcher, origin: (usize, usize)) {
		let constants = push([origin.0 as f32, origin.1 as f32, self.sizes.sand as f32, 0.0], [0.0; 4]);
		let side = (super::images::WINDOW_CELLS).div_ceil(8);
		dispatcher.compute_default(self.pipelines.readback_pack, self.parity.variant(), &constants, [side, side, 1]);
	}

	/// Rebuilds the sand grid and the fine relief from the uploaded heights and starts the water
	/// anew (after the island is replaced).
	pub fn reset_sand(&mut self) {
		self.sand.reset();
		self.sand_grid.reset();
		self.relief.reset();
		self.footsteps.reset();
		self.water.reset();
	}

	/// Sends one big solitary wave (height and period from the settings) towards the beach.
	pub fn send_big_wave(&mut self) {
		self.water.send_big_wave(self.settings.big_wave_height, self.settings.big_wave_period);
	}

	pub fn big_wave_in_flight(&self) -> bool {
		self.water.big_wave_in_flight()
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.sand.destroy(context);
		self.sand_grid.destroy(context);
		self.relief.destroy(context);
		self.water.destroy(context);
		let pipelines = &self.pipelines;
		for pipeline in [pipelines.caustics, pipelines.readback_pack] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
