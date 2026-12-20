//! Per-frame ordering of the simulation passes and ping-pong parity bookkeeping.

use ash::vk;

use super::dispatch::{push, Dispatcher};
use super::images::GridSizes;
use super::params::{record_params, SimParams};
use super::sand::{SandFrame, SandSystem};
use super::sand_grid::{self, SandGrid};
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

/// Scene state the sand system needs besides the tool.
pub struct SandScene<'a> {
	pub player_feet: glam::Vec3,
	/// The player walks on the ground: feet leave prints in the sand.
	pub player_walking: bool,
	/// Rocks: resting contacts and imprints of moving rocks.
	pub rocks: &'a crate::world::rocks::sand_contact::RockSandFrame,
	pub resources: &'a super::sand::SandResources,
	pub pour: Option<super::sand::pour::SandPour>,
}

pub struct Simulation {
	pipelines: Pipelines,
	pub sand: SandSystem,
	/// The main sand grid over the whole domain.
	pub sand_grid: SandGrid,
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
			sand: SandSystem::new(context, descriptors, sizes.sand, domain_size),
			sand_grid: SandGrid::new(context, descriptors, sizes, domain_size),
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

	/// Plans the frame: the water's substeps, the sand's tools and movers, and all parameters of the
	/// simulation core. Call before the globals are written: the drift blend goes there.
	pub fn plan(&mut self, frame_dt: f32, environment: &crate::environment::Environment, tool: &ToolCommand) {
		let sea = SeaInput::new(self.settings, environment);
		self.water.plan(frame_dt, &sea, &mut self.params);
		// Inside the sand detail window the detail stamps edit the sand (sand_detail_stamp.comp);
		// grabbing is handled by the sand clump system (src/sim/sand/clump.rs).
		let outside_detail = !super::sand::detail_stamps::detail_handles_tool(tool, &self.sand.window);
		let settings = self.settings;
		self.sand_grid.plan(frame_dt, &settings, water::SEA_LEVEL, tool, outside_detail, &mut self.params);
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
		// soaks into, and the seepage the water takes in on its next step.
		self.sand_grid.record(dispatcher, self.parity.variant(), &mut self.parity.sim, tiles_buffer, mark);
		debug_assert_eq!(self.parity.sim, expected, "the frame swapped other pairs than drawn_parity predicts");
		self.frames_recorded += 1;

		// Detail window, clumps and particles work on the final coarse terrain of the frame.
		let sand_frame = SandFrame {
			dispatcher,
			variant: self.parity.variant(),
			frame_dt,
			tool,
			window: &self.sand.window,
			player_feet: sand_scene.player_feet,
			player_walking: sand_scene.player_walking,
			rocks: sand_scene.rocks,
			resources: sand_scene.resources,
			pour: sand_scene.pour,
		};
		self.sand.stages.record(&sand_frame, mark);
		self.sand.window.mark_synced();

		// Caustics are refreshed at half rate; the pattern changes smoothly enough.
		if self.frames_recorded % 2 == 0 {
			let side = self.sizes.water.div_ceil(8);
			dispatcher.compute_default(pipelines.caustics, self.parity.variant(), &push([0.0; 4], [0.0; 4]), [side, side, 1]);
		}
		mark("sim_caustics");
	}

	/// Packs the sand and the water around the player for the CPU readback (RGBA32_WINDOW_SAND and
	/// RGBA32_WINDOW_WATER), on the sand grid from `origin` (sand cells). Records after everything
	/// that changes the sand or the water this frame.
	pub fn record_window(&self, dispatcher: &Dispatcher, origin: (usize, usize)) {
		let constants = push([origin.0 as f32, origin.1 as f32, self.sizes.sand as f32, 0.0], [0.0; 4]);
		let side = (super::images::WINDOW_CELLS).div_ceil(8);
		dispatcher.compute_default(self.pipelines.readback_pack, self.parity.variant(), &constants, [side, side, 1]);
	}

	/// Rebuilds the sand grid and the detail window from the uploaded heights and starts the water
	/// anew (after the island is replaced).
	pub fn reset_sand(&mut self) {
		self.sand.reset();
		self.sand_grid.reset();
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
		self.water.destroy(context);
		let pipelines = &self.pipelines;
		for pipeline in [pipelines.caustics, pipelines.readback_pack] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
