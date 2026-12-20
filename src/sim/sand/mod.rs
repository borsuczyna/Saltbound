//! Sand system on top of the coarse simulation: a high-resolution detail window around the
//! player, held clumps and granular particles. See `docs/sand_architecture.md`.
//!
//! Pass order every frame (after the coarse sand / water solver):
//! 1. `DetailSync::record_measure_and_apply` - pushes coarse changes into the detail window.
//! 2. `DetailEditing::record` - stamps (dig, deposit, footprints, rock contact) and relaxation.
//! 3. `ClumpSystem::record` - cutting (emits the clump's grains as HELD particles), carrying
//!    and releasing held clumps.
//! 4. `ParticleSystem::record` - granular flight, sliding and deposition.
//! 5. `ClumpSystem::record_fields` - density grids of held and landing clumps (merged surface).
//! 6. `DetailSync::record_resolve` - averages the detail window back into the sim heightfield.

pub mod audit;
pub mod clump;
pub mod detail_editing;
pub mod detail_relaxation;
pub mod detail_resources;
pub mod detail_stamps;
pub mod footsteps;
pub mod particle_buffers;
pub mod particles;
pub mod pour;
pub mod resources;
pub mod sync;
pub mod window;

use super::dispatch::Dispatcher;
use super::tools::ToolCommand;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::VulkanContext;

pub use resources::SandResources;
pub use window::DetailWindow;

/// Everything a sand stage needs to record its passes for one frame.
pub struct SandFrame<'a> {
	pub dispatcher: &'a Dispatcher<'a>,
	pub variant: usize,
	pub frame_dt: f32,
	pub tool: &'a ToolCommand,
	pub window: &'a DetailWindow,
	/// Player feet position (world), for footprints.
	pub player_feet: glam::Vec3,
	/// The player walks on the ground (not flying, swimming or jumping): feet leave prints.
	pub player_walking: bool,
	/// GPU resources of the sand system (handles for indirect dispatches, transfers).
	pub resources: &'a SandResources,
	/// Rocks: resting contacts and imprints of moving rocks (detail editing, kinds 5 and 6).
	pub rocks: &'a crate::world::rocks::sand_contact::RockSandFrame,
	/// Debug pour released this frame (particle system test emitter).
	pub pour: Option<pour::SandPour>,
}

/// The detail window placement plus the GPU stages working on it. The two are separate fields
/// so a frame description can borrow the window while the stages record.
pub struct SandSystem {
	pub window: DetailWindow,
	pub stages: SandStages,
}

pub struct SandStages {
	sync: sync::DetailSync,
	editing: detail_editing::DetailEditing,
	clumps: clump::ClumpSystem,
	particles: particles::ParticleSystem,
}

impl SandSystem {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors, sim_resolution: u32, domain_size: f32) -> Self {
		Self {
			window: DetailWindow::new(sim_resolution, domain_size),
			stages: SandStages {
				sync: sync::DetailSync::new(context, descriptors),
				editing: detail_editing::DetailEditing::new(context, descriptors),
				clumps: clump::ClumpSystem::new(context, descriptors),
				particles: particles::ParticleSystem::new(context, descriptors),
			},
		}
	}

	/// Forces the whole window to be rebuilt from the sim heightfield (island regenerated).
	pub fn reset(&mut self) {
		self.window.reset();
		self.stages.editing.reset();
		self.stages.clumps.reset();
	}

	pub fn destroy(&self, context: &VulkanContext) {
		let stages = &self.stages;
		stages.sync.destroy(context);
		stages.editing.destroy(context);
		stages.clumps.destroy(context);
		stages.particles.destroy(context);
	}
}

impl SandStages {
	/// Records every sand stage in order. `mark` labels GPU profiler stages.
	pub fn record(&mut self, frame: &SandFrame, mark: &mut dyn FnMut(&'static str)) {
		self.sync.record_measure_and_apply(frame);
		self.editing.record(frame);
		mark("sand_detail");
		self.clumps.record(frame);
		mark("sand_clumps");
		self.particles.record(frame);
		mark("sand_particles");
		self.clumps.record_fields(frame);
		mark("sand_clump_fields");
		self.sync.record_resolve(frame);
		mark("sand_resolve");
	}
}
