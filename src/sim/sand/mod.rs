//! Grains and sand in hand on top of the main sand grid and the fine relief: held clumps and
//! granular particles. See `docs/sand_architecture.md`.
//!
//! Pass order every frame (after the main grid has moved, before the fine relief):
//! 1. `ClumpSystem::record` - cutting (emits the clump's grains as HELD particles), carrying
//!    and releasing held clumps.
//! 2. `ParticleSystem::record` - launches, granular flight, sliding and deposition; the height
//!    changes of grains and cuts are applied to the main grid and handed to the fine relief.
//! 3. `ClumpSystem::record_fields` - density grids of held and landing clumps (merged surface),
//!    recorded by the simulation after the fine relief.

pub mod audit;
pub mod clump;
pub mod craters;
pub mod footsteps;
pub mod particle_buffers;
pub mod particles;
pub mod pour;
pub mod resources;

use super::dispatch::Dispatcher;
use super::tools::ToolCommand;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::VulkanContext;

pub use resources::SandResources;

/// Everything a sand stage needs to record its passes for one frame.
pub struct SandFrame<'a> {
	pub dispatcher: &'a Dispatcher<'a>,
	pub variant: usize,
	pub frame_dt: f32,
	pub tool: &'a ToolCommand,
	/// GPU resources of the sand system (handles for indirect dispatches, transfers).
	pub resources: &'a SandResources,
	/// Sand set flying this frame: the debug pour and the sand thrown out of craters.
	pub launches: &'a [pour::SandPour],
}

/// The GPU stages of the grains and the sand in hand.
pub struct SandSystem {
	clumps: clump::ClumpSystem,
	particles: particles::ParticleSystem,
}

impl SandSystem {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		Self {
			clumps: clump::ClumpSystem::new(context, descriptors),
			particles: particles::ParticleSystem::new(context, descriptors),
		}
	}

	/// Forgets the held sand (the GPU buffers are cleared with the sand resources).
	pub fn reset(&mut self) {
		self.clumps.reset();
	}

	/// Records the held sand and the grains. `mark` labels GPU profiler stages.
	pub fn record(&mut self, frame: &SandFrame, mark: &mut dyn FnMut(&'static str)) {
		self.clumps.record(frame);
		mark("sand_clumps");
		self.particles.record(frame);
		mark("sand_particles");
	}

	/// Density grids of the held and landing clumps, after the fine relief of this frame.
	pub fn record_fields(&mut self, frame: &SandFrame, mark: &mut dyn FnMut(&'static str)) {
		self.clumps.record_fields(frame);
		mark("sand_clump_fields");
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.clumps.destroy(context);
		self.particles.destroy(context);
	}
}
