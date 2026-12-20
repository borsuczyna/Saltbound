//! Per-frame ordering of the simulation passes and ping-pong parity bookkeeping.

use ash::vk;

use super::big_wave::BigWave;
use super::climate::WaterClimate;
use super::dispatch::{push, push_full, push_wide, Dispatcher};
use super::sand::{SandFrame, SandSystem};
use super::tools::{ToolCommand, ToolMode};
use crate::config::SimSettings;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

/// Extra solver sub-steps per frame during the first frames, so swell has crossed the domain at start-up.
const SPIN_UP_FRAMES: u32 = 150;
/// After the last tool use the sand keeps full avalanche relaxation for this many frames.
const ACTIVE_SAND_FRAMES: u32 = 180;
/// Avalanche passes per frame while nobody edits the sand (waves still erode slowly).
const IDLE_AVALANCHE_ITERATIONS: u32 = 1;
const SPIN_UP_EXTRA_SUBSTEPS: u32 = 20;
const SPIN_UP_SECONDS: f32 = 20.0;

struct Pipelines {
	avalanche: vk::Pipeline,
	tool: vk::Pipeline,
	handful: vk::Pipeline,
	flux: vk::Pipeline,
	water_update: vk::Pipeline,
	erosion: vk::Pipeline,
	sediment_advect: vk::Pipeline,
	foam: vk::Pipeline,
	caustics: vk::Pipeline,
}

/// Which half of every ping-pong pair is currently the "source".
#[derive(Clone, Copy, Default)]
pub struct Parity {
	pub terrain: usize,
	pub sediment: usize,
	pub foam: usize,
}

impl Parity {
	pub fn variant(&self) -> usize {
		GlobalDescriptors::variant(self.terrain, self.sediment, self.foam)
	}
}

/// Scene state the sand system needs besides the tool.
pub struct SandScene<'a> {
	pub player_feet: glam::Vec3,
	/// The player walks on the ground: feet leave prints in the sand.
	pub player_walking: bool,
	pub rock: Option<glam::Vec3>,
	pub resources: &'a super::sand::SandResources,
	pub pour: Option<super::sand::pour::SandPour>,
}

pub struct Simulation {
	pipelines: Pipelines,
	pub sand: SandSystem,
	pub parity: Parity,
	pub settings: SimSettings,
	resolution: u32,
	cell_size: f32,
	/// Simulation clock (s); starts negative so the wave-maker has already filled the domain with swell.
	sim_time: f32,
	frames_recorded: u32,
	frames_since_tool: u32,
	/// Solitary wave sent from the panel, if one is in flight.
	big_wave: BigWave,
}

impl Simulation {
	pub fn new(
		context: &VulkanContext,
		descriptors: &GlobalDescriptors,
		settings: SimSettings,
		resolution: u32,
		domain_size: f32,
	) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		let pipelines = Pipelines {
			avalanche: make("sand_avalanche.comp"),
			tool: make("sand_tool.comp"),
			handful: make("handful.comp"),
			flux: make("water_flux.comp"),
			water_update: make("water_update.comp"),
			erosion: make("sand_erosion.comp"),
			sediment_advect: make("sediment_advect.comp"),
			foam: make("foam.comp"),
			caustics: make("caustics.comp"),
		};
		Self {
			pipelines,
			sand: SandSystem::new(context, descriptors, resolution, domain_size),
			parity: Parity::default(),
			settings,
			resolution,
			cell_size: domain_size / resolution as f32,
			sim_time: -SPIN_UP_SECONDS,
			frames_recorded: 0,
			frames_since_tool: ACTIVE_SAND_FRAMES,
			big_wave: BigWave::default(),
		}
	}

	fn groups(&self) -> [u32; 3] {
		let count = self.resolution.div_ceil(8);
		[count, count, 1]
	}

	/// Records every simulation pass for this frame.
	/// `mark` is called after each stage with its name (used by the GPU profiler).
	pub fn record(
		&mut self,
		dispatcher: &Dispatcher,
		frame_dt: f32,
		tool: &ToolCommand,
		sand_scene: &SandScene,
		mark: &mut dyn FnMut(&'static str),
	) {
		let groups = self.groups();
		let settings = self.settings;
		let pipelines = &self.pipelines;

		// One workgroup handles pickup, flight and landing, including frames
		// where the button is up. No CPU readback or inventory counter.
		let grab = tool.mode == ToolMode::Grab;
		let hand = push(
			[tool.center.x, tool.center.y, tool.radius, if grab { 1.0 } else { 0.0 }],
			[frame_dt, tool.amount, 0.0, 0.0],
		);
		dispatcher.compute_default(pipelines.handful, self.parity.variant(), &hand, [1, 1, 1]);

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

		mark("sim_avalanche");
		let substeps = ((frame_dt / settings.max_substep).ceil() as u32).clamp(1, settings.max_substeps);
		let substep_dt = (frame_dt / substeps as f32).min(settings.max_substep);
		let spin_up = if self.frames_recorded < SPIN_UP_FRAMES { SPIN_UP_EXTRA_SUBSTEPS } else { 0 };
		self.frames_recorded += 1;
		self.big_wave.expire(self.sim_time);
		let big_wave = self.big_wave.gpu_parameters();
		let foam = push([substep_dt, settings.foam_gain, settings.foam_decay, settings.veil_decay], [0.0; 4]);
		for _ in 0..substeps + spin_up {
			let flux = push_full(
				[substep_dt, settings.manning_roughness, settings.water_viscosity, settings.water_drag],
				[settings.water_roughness_damping, settings.advection_strength, 0.0, 0.0],
				[settings.boundary_strength, settings.swell_amplitude, settings.swell_period, self.sim_time],
				big_wave,
			);
			dispatcher.compute_default(pipelines.flux, self.parity.variant(), &flux, groups);
			// Transport both bubble populations with this substep's limited
			// face fluxes, before water_update overwrites the donor depths.
			dispatcher.compute_default(pipelines.foam, self.parity.variant(), &foam, groups);
			self.parity.foam ^= 1;
			let update = push_wide(
				[substep_dt, settings.boundary_strength, settings.swell_amplitude, settings.swell_period],
				[self.sim_time, 0.0, 0.0, 0.0],
				big_wave,
			);
			dispatcher.compute_default(pipelines.water_update, self.parity.variant(), &update, groups);
			self.sim_time += substep_dt;
		}
		mark("sim_water");

		let erosion = push_wide(
			[frame_dt, settings.erode_rate, settings.deposit_rate, settings.capacity_factor],
			[
				settings.infiltration_rate,
				settings.groundwater_drain,
				settings.wet_rate,
				settings.evaporation_rate,
			],
			[settings.seep_rate, settings.water_table_level, settings.moisture_drain_down, 0.0],
		);
		dispatcher.compute_default(pipelines.erosion, self.parity.variant(), &erosion, groups);
		self.parity.terrain ^= 1;
		mark("sim_erosion");

		// Detail window, clumps and particles work on the final coarse terrain of the frame.
		let sand_frame = SandFrame {
			dispatcher,
			variant: self.parity.variant(),
			frame_dt,
			tool,
			window: &self.sand.window,
			player_feet: sand_scene.player_feet,
			player_walking: sand_scene.player_walking,
			rock: sand_scene.rock,
			resources: sand_scene.resources,
			pour: sand_scene.pour,
		};
		self.sand.stages.record(&sand_frame, mark);
		self.sand.window.mark_synced();

		let advect = push([frame_dt, 0.0, 0.0, 0.0], [0.0; 4]);
		dispatcher.compute_default(pipelines.sediment_advect, self.parity.variant(), &advect, groups);
		mark("sim_sediment");
		self.parity.sediment ^= 1;

		// Caustics are refreshed at half rate; the pattern changes smoothly enough.
		if self.frames_recorded % 2 == 0 {
			dispatcher.compute_default(pipelines.caustics, self.parity.variant(), &push([0.0; 4], [0.0; 4]), groups);
		}
		mark("sim_caustics");
	}

	/// Rebuilds the detail window from the sim heightfield (after the island is replaced).
	pub fn reset_sand(&mut self) {
		self.sand.reset();
	}

	/// Swell parameters and the solver clock after this frame's substeps, for the open-ocean surface.
	pub fn climate(&self) -> WaterClimate {
		WaterClimate::new(self.settings.swell_amplitude, self.settings.swell_period, self.sim_time, self.big_wave)
	}

	/// Sends one big solitary wave (height and period from the settings) towards the beach.
	pub fn send_big_wave(&mut self) {
		let domain_size = self.cell_size * self.resolution as f32;
		self.big_wave =
			BigWave::launch(self.sim_time, self.settings.big_wave_height, self.settings.big_wave_period, domain_size);
	}

	pub fn big_wave_in_flight(&self) -> bool {
		self.big_wave.in_flight()
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.sand.destroy(context);
		let pipelines = &self.pipelines;
		for pipeline in [
			pipelines.avalanche,
			pipelines.tool,
			pipelines.handful,
			pipelines.flux,
			pipelines.water_update,
			pipelines.erosion,
			pipelines.sediment_advect,
			pipelines.foam,
			pipelines.caustics,
		] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
