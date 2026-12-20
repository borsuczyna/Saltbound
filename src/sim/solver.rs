//! Per-frame ordering of the simulation passes and ping-pong parity bookkeeping.

use ash::vk;

use super::dispatch::{push, Dispatcher};
use super::images::GridSizes;
use super::params::{record_params, SimParams};
use super::sand::{SandFrame, SandSystem};
use super::tools::{ToolCommand, ToolMode};
use super::water::{SeaInput, Water, FRAME_SWAPS};
use crate::config::SimSettings;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Buffer, VulkanContext};

/// Frames after start-up during which the sand keeps full avalanche relaxation.
const SPIN_UP_FRAMES: u32 = 150;
/// After the last tool use the sand keeps full avalanche relaxation for this many frames.
const ACTIVE_SAND_FRAMES: u32 = 180;
/// Avalanche passes per frame while nobody edits the sand.
const IDLE_AVALANCHE_ITERATIONS: u32 = 1;

struct Pipelines {
	avalanche: vk::Pipeline,
	tool: vk::Pipeline,
	caustics: vk::Pipeline,
	readback_pack: vk::Pipeline,
}

/// Which half of every ping-pong pair is currently the "source".
#[derive(Clone, Copy, Default)]
pub struct Parity {
	/// Sand heightfield: selects the descriptor set variant.
	pub terrain: usize,
	/// One bit per pair of the simulation core (`sim::images::pair`).
	pub sim: u32,
}

impl Parity {
	pub fn variant(&self) -> usize {
		GlobalDescriptors::variant(self.terrain)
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
	pub water: Water,
	pub parity: Parity,
	pub settings: SimSettings,
	sizes: GridSizes,
	cell_size: f32,
	/// This frame's parameters of the simulation core (binding 150).
	params: Box<SimParams>,
	frames_recorded: u32,
	frames_since_tool: u32,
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
			avalanche: make("sand_avalanche.comp"),
			tool: make("sand_tool.comp"),
			caustics: make("caustics.comp"),
			readback_pack: make("sim_readback_pack.comp"),
		};
		Self {
			pipelines,
			sand: SandSystem::new(context, descriptors, sizes.sand, domain_size),
			water: Water::new(context, descriptors, sizes, domain_size),
			parity: Parity::default(),
			settings,
			sizes,
			cell_size: domain_size / sizes.sand as f32,
			params: Box::new(bytemuck::Zeroable::zeroed()),
			frames_recorded: 0,
			frames_since_tool: ACTIVE_SAND_FRAMES,
		}
	}

	fn sand_groups(&self) -> [u32; 3] {
		let count = self.sizes.sand.div_ceil(8);
		[count, count, 1]
	}

	/// Parity mask of the simulation core once this frame's passes have run: what everything drawn
	/// after the simulation reads (`G.simGrid.w`).
	pub fn drawn_parity(&self) -> u32 {
		self.parity.sim ^ FRAME_SWAPS
	}

	/// `G.simGrid`: water cells per side, metres per water cell, drift blend, parity after the frame.
	pub fn grid_globals(&self) -> [f32; 4] {
		[self.sizes.water as f32, self.water.dx(), self.water.drift_mix(), f32::from_bits(self.drawn_parity())]
	}

	/// Takes in what the GPU measured in a frame that has finished (the counter buffer).
	pub fn observe(&mut self, counters: &[u32]) {
		self.water.observe(counters);
	}

	/// Plans the frame: the water's substeps and all parameters of the simulation core. Call before
	/// the globals are written: the drift blend goes there.
	pub fn plan(&mut self, frame_dt: f32, environment: &crate::environment::Environment) {
		let sea = SeaInput::new(self.settings, environment);
		self.water.plan(frame_dt, &sea, &mut self.params);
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
		mark: &mut dyn FnMut(&'static str),
	) {
		let groups = self.sand_groups();
		let settings = self.settings;
		let pipelines = &self.pipelines;
		record_params(dispatcher, params_buffer, &self.params);

		// Grabbing is handled by the sand clump system (src/sim/sand/clump.rs) after the coarse passes.
		let grab = tool.mode == ToolMode::Grab;
		// Inside the sand detail window the detail stamps edit the sand (sand_detail_stamp.comp).
		let detail_tool = super::sand::detail_stamps::detail_handles_tool(tool, &self.sand.window);
		if !grab && tool.mode != ToolMode::None && !detail_tool {
			let constants = push(
				[tool.center.x, tool.center.y, tool.radius, tool.mode as u32 as f32],
				[tool.amount, tool.direction.x, tool.direction.y, (tool.radius * 1.4 / self.cell_size).round()],
			);
			dispatcher.compute_default(pipelines.tool, self.parity.variant(), &constants, groups);
			self.parity.terrain ^= 1;
		}
		// Grabbing and throwing sand also reshapes the surface: keep full relaxation for a while.
		if tool.mode != ToolMode::None {
			self.frames_since_tool = 0;
		} else {
			self.frames_since_tool = self.frames_since_tool.saturating_add(1);
		}

		mark("sim_tool");
		let avalanche = push(
			[settings.avalanche_rate, settings.moisture_diffusion, settings.disturbance_gain, 0.0],
			[0.0; 4],
		);
		// Full relaxation only while the sand is being edited; idle sand changes slowly.
		let sand_active = self.frames_since_tool < ACTIVE_SAND_FRAMES || self.frames_recorded < SPIN_UP_FRAMES;
		let avalanche_iterations =
			if sand_active { settings.avalanche_iterations } else { IDLE_AVALANCHE_ITERATIONS.min(settings.avalanche_iterations) };
		for _ in 0..avalanche_iterations {
			dispatcher.compute_default(pipelines.avalanche, self.parity.variant(), &avalanche, groups);
			self.parity.terrain ^= 1;
		}
		self.frames_recorded += 1;
		mark("sim_avalanche");

		self.water.record(dispatcher, self.parity.variant(), &mut self.parity.sim, mark);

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

	/// Packs the water around the player for the CPU readback (RGBA32_WINDOW_WATER), on the sand
	/// grid from `origin` (sand cells). Records after everything that changes the water this frame.
	pub fn record_window(&self, dispatcher: &Dispatcher, origin: (usize, usize)) {
		let constants = push([origin.0 as f32, origin.1 as f32, self.sizes.sand as f32, 0.0], [0.0; 4]);
		let side = (super::images::WINDOW_CELLS).div_ceil(8);
		dispatcher.compute_default(self.pipelines.readback_pack, self.parity.variant(), &constants, [side, side, 1]);
	}

	/// Rebuilds the detail window from the sim heightfield and starts the water anew (after the
	/// island is replaced).
	pub fn reset_sand(&mut self) {
		self.sand.reset();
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
		self.water.destroy(context);
		let pipelines = &self.pipelines;
		for pipeline in [pipelines.avalanche, pipelines.tool, pipelines.caustics, pipelines.readback_pack] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
