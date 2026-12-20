//! Granular sand particles: flight, sliding over rocks, residue and deposition.
//!
//! Design (see docs/sand_architecture.md, "Particles"):
//! - Particles are discrete parcels of sand (~0.26 cm^3 for a released clump) in a compacted
//!   pool: every frame the survivors are moved to slots [0, alive), so all passes run as
//!   indirect dispatches over exactly the live range and cost nothing when it is empty.
//! - Granular interaction is a 2.5D shallow layer: particles lying on a surface splat their
//!   volume into a hashed XZ grid; the layer thickness gives a pressure gradient (spreading,
//!   piling at the angle of repose) and the landing height for flying sand. No neighbour
//!   search, no tunnelling, stable at the frame step.
//! - Sand at rest on the sand joins the main grid and the fine relief through the change images
//!   (`shaders/common/sand_deposit.glsl`), which this system applies (and clears) before the fine
//!   relief works. Sand at rest on the rock stays as a capped residue layer.
//!
//! Frame: clear grids -> [launches] -> prepare -> splat layer -> simulate (+ compaction)
//! -> finalize -> gather (+ shadow map) -> light -> apply the changes of the sand.

use ash::vk;

use super::particle_buffers::{
	COARSE_DEPOSIT_ARGS_OFFSET, GATHER_ARGS_OFFSET, SIMULATE_ARGS_OFFSET,
};
use super::pour::SandPour;
use super::SandFrame;
use crate::sim::dispatch::{push, push_full, Push};
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

/// Fixed sub-steps per frame (frame dt is at most 1/20 s).
const SUBSTEPS: f32 = 2.0;
/// Share of the pool that may rest on rocks as residue.
const RESIDUE_SHARE: u32 = 32;
/// Typical rendered particle radius (m), pads the shadow map bounds.
const TYPICAL_RADIUS: f32 = 0.005;
/// Optical depth of one particle over an area of volume^(2/3) (a packed layer is opaque).
const SHADOW_DENSITY: f32 = 1.6;
const EMIT_GROUP_SIZE: u32 = 256;

struct Pipelines {
	emit: vk::Pipeline,
	prepare: vk::Pipeline,
	splat: vk::Pipeline,
	simulate: vk::Pipeline,
	finalize: vk::Pipeline,
	gather: vk::Pipeline,
	light: vk::Pipeline,
	deposit: vk::Pipeline,
}

impl Pipelines {
	fn all(&self) -> [vk::Pipeline; 8] {
		[self.emit, self.prepare, self.splat, self.simulate, self.finalize, self.gather, self.light, self.deposit]
	}
}

pub struct ParticleSystem {
	pipelines: Pipelines,
	frame_index: u32,
}

impl ParticleSystem {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			pipelines: Pipelines {
				emit: make("sand_particle_emit.comp"),
				prepare: make("sand_particle_prepare.comp"),
				splat: make("sand_particle_splat.comp"),
				simulate: make("sand_particle_simulate.comp"),
				finalize: make("sand_particle_finalize.comp"),
				gather: make("sand_particle_gather.comp"),
				light: make("sand_particle_light.comp"),
				deposit: make("sand_particle_deposit.comp"),
			},
			frame_index: 0,
		}
	}

	pub fn record(&mut self, frame: &SandFrame) {
		let dispatcher = frame.dispatcher;
		let context = dispatcher.context;
		let resources = frame.resources;
		self.frame_index = self.frame_index.wrapping_add(1);

		resources.particle_buffers.record_clear(context, dispatcher.command_buffer);
		memory_barrier(context, dispatcher.command_buffer);

		for launch in frame.launches {
			self.record_pour(frame, launch);
		}

		let none = push([0.0; 4], [0.0; 4]);
		let pipelines = &self.pipelines;
		dispatcher.compute_default(pipelines.prepare, frame.variant, &none, [1, 1, 1]);
		self.dispatch_indirect(frame, pipelines.splat, &none, SIMULATE_ARGS_OFFSET);

		let residue_cap = resources.particle_capacity / RESIDUE_SHARE;
		let simulate = push(
			[frame.frame_dt, SUBSTEPS, residue_cap as f32, (self.frame_index % (1 << 20)) as f32],
			[0.0; 4],
		);
		self.dispatch_indirect(frame, pipelines.simulate, &simulate, SIMULATE_ARGS_OFFSET);
		dispatcher.compute_default(pipelines.finalize, frame.variant, &push([TYPICAL_RADIUS, 0.0, 0.0, 0.0], [0.0; 4]), [1, 1, 1]);

		self.dispatch_indirect(frame, pipelines.gather, &push([SHADOW_DENSITY, 0.0, 0.0, 0.0], [0.0; 4]), GATHER_ARGS_OFFSET);
		self.dispatch_indirect(frame, pipelines.light, &none, GATHER_ARGS_OFFSET);

		self.dispatch_indirect(frame, pipelines.deposit, &none, COARSE_DEPOSIT_ARGS_OFFSET);
	}

	fn record_pour(&self, frame: &SandFrame, pour: &SandPour) {
		// A negative soil share tells the emitter to take that of the ground below.
		let soil = pour.soil.map_or(-1.0, |share| share.clamp(0.0, 1.0));
		let constants = push_full(
			[pour.centre.x, pour.centre.y, pour.centre.z, pour.radius],
			[pour.thickness, pour.particle_count as f32, pour.particle_volume(), pour.moisture],
			[pour.velocity.x, pour.velocity.y, pour.velocity.z, pour.random_speed],
			[soil, 0.0, 0.0, 0.0],
		);
		let groups = pour.particle_count.div_ceil(EMIT_GROUP_SIZE);
		frame.dispatcher.compute_default(self.pipelines.emit, frame.variant, &constants, [groups, 1, 1]);
	}

	/// Dispatch whose group counts were written by a previous pass into the control block.
	fn dispatch_indirect(&self, frame: &SandFrame, pipeline: vk::Pipeline, constants: &Push, offset: u64) {
		let dispatcher = frame.dispatcher;
		let context = dispatcher.context;
		dispatcher.bind(vk::PipelineBindPoint::COMPUTE, pipeline, frame.variant, constants);
		unsafe {
			context.device.cmd_dispatch_indirect(dispatcher.command_buffer, frame.resources.particle_control.buffer, offset);
		}
		memory_barrier(context, dispatcher.command_buffer);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in self.pipelines.all() {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
