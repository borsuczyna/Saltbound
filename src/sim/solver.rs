//! Per-frame ordering of the simulation passes and ping-pong parity bookkeeping.

use ash::vk;

use super::dispatch::{push, push_wide, Dispatcher};
use super::tools::{ToolCommand, ToolMode};
use crate::config::SimSettings;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

/// Extra solver sub-steps per frame during the first frames, so swell has crossed the domain at start-up.
const SPIN_UP_FRAMES: u32 = 150;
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

pub struct Simulation {
	pipelines: Pipelines,
	pub parity: Parity,
	pub settings: SimSettings,
	resolution: u32,
	cell_size: f32,
	/// Simulation clock (s); starts negative so the wave-maker has already filled the domain with swell.
	sim_time: f32,
	frames_recorded: u32,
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
			parity: Parity::default(),
			settings,
			resolution,
			cell_size: domain_size / resolution as f32,
			sim_time: -SPIN_UP_SECONDS,
			frames_recorded: 0,
		}
	}

	fn groups(&self) -> [u32; 3] {
		let count = self.resolution.div_ceil(8);
		[count, count, 1]
	}

	/// Records every simulation pass for this frame.
	pub fn record(&mut self, dispatcher: &Dispatcher, frame_dt: f32, tool: &ToolCommand) {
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

		if !grab && tool.mode != ToolMode::None {
			let constants = push(
				[tool.center.x, tool.center.y, tool.radius, tool.mode as u32 as f32],
				[tool.amount, tool.direction.x, tool.direction.y, (tool.radius * 1.4 / self.cell_size).round()],
			);
			dispatcher.compute_default(pipelines.tool, self.parity.variant(), &constants, groups);
			self.parity.terrain ^= 1;
		}

		let avalanche = push(
			[settings.avalanche_rate, settings.moisture_diffusion, settings.disturbance_gain, 0.0],
			[0.0; 4],
		);
		for _ in 0..settings.avalanche_iterations {
			dispatcher.compute_default(pipelines.avalanche, self.parity.variant(), &avalanche, groups);
			self.parity.terrain ^= 1;
		}

		let substeps = ((frame_dt / settings.max_substep).ceil() as u32).clamp(1, settings.max_substeps);
		let substep_dt = (frame_dt / substeps as f32).min(settings.max_substep);
		let spin_up = if self.frames_recorded < SPIN_UP_FRAMES { SPIN_UP_EXTRA_SUBSTEPS } else { 0 };
		self.frames_recorded += 1;
		let foam = push([substep_dt, settings.foam_gain, settings.foam_decay, 0.0], [0.0; 4]);
		for _ in 0..substeps + spin_up {
			let flux = push_wide(
				[substep_dt, settings.manning_roughness, settings.water_viscosity, settings.water_drag],
				[settings.water_roughness_damping, settings.advection_strength, 0.0, 0.0],
				[settings.boundary_strength, settings.swell_amplitude, settings.swell_period, self.sim_time],
			);
			dispatcher.compute_default(pipelines.flux, self.parity.variant(), &flux, groups);
			// Transport both bubble populations with this substep's limited
			// face fluxes, before water_update overwrites the donor depths.
			dispatcher.compute_default(pipelines.foam, self.parity.variant(), &foam, groups);
			self.parity.foam ^= 1;
			let update = push(
				[substep_dt, settings.boundary_strength, settings.swell_amplitude, settings.swell_period],
				[self.sim_time, 0.0, 0.0, 0.0],
			);
			dispatcher.compute_default(pipelines.water_update, self.parity.variant(), &update, groups);
			self.sim_time += substep_dt;
		}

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

		let advect = push([frame_dt, 0.0, 0.0, 0.0], [0.0; 4]);
		dispatcher.compute_default(pipelines.sediment_advect, self.parity.variant(), &advect, groups);
		self.parity.sediment ^= 1;

		dispatcher.compute_default(pipelines.caustics, self.parity.variant(), &push([0.0; 4], [0.0; 4]), groups);
	}

	pub fn destroy(&self, context: &VulkanContext) {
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
