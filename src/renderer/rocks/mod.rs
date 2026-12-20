//! GPU side of the rock field.
//!
//! Per frame, before the simulation (`record_prepare`):
//! 1. pending instance data is copied into the field buffer (vkCmdUpdateBuffer),
//! 2. on the first upload the archetypes are baked into the distance atlas (`rock_bake.comp`), and
//!    their surface seen from the centre into the surface buffer (`rock_surface_bake.comp`),
//! 3. the world and sun acceleration grids are rebuilt (`rock_grid.comp`, the sun moves),
//! 4. whenever a rock moved, started or stopped moving, the rocks are traced into the solid map of
//!    the water grid (`solid_map.comp`): top, resting top, moving underside and underside, which
//!    block, squeeze and displace the water and press the sand.
//!
//! After the simulation (`record_wetness`) the per-rock wetness maps follow the water
//! (`rock_wetness.comp`, from the baked surface). Drawing happens in the opaque pass (`scene.rs`,
//! rock_field.vert/frag).

mod gpu_layout;
mod pose_changes;
mod resources;

use ash::vk;

use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;
use crate::world::rocks::archetypes::ARCHETYPES;
use crate::world::rocks::RockInstance;
use pose_changes::PoseTracker;

pub use gpu_layout::MAX_INSTANCES;
pub use pose_changes::{PoseChanges, RockBounds};
pub use resources::RockResources;

/// Vertices of one proxy box (rock_field.vert).
pub const PROXY_VERTICES: u32 = 36;
/// Seconds for the water film on a rock to evaporate to 1/e.
const DRYING_TIME_CONSTANT: f32 = 14.0;

struct Pipelines {
	bake: vk::Pipeline,
	surface_bake: vk::Pipeline,
	grid: vk::Pipeline,
	solid_map: vk::Pipeline,
	wetness: vk::Pipeline,
}

pub struct RockRenderer {
	pub resources: RockResources,
	pipelines: Pipelines,
	/// Cells per side of the water grid the solid map covers.
	water_resolution: u32,
	/// Field buffer bytes to upload, and whether the static rock data must refresh.
	pending_upload: Option<(Vec<u8>, bool)>,
	instance_count: u32,
	baked: bool,
	/// Compares each upload with the previous one.
	poses: PoseTracker,
	/// The solid map must be rebuilt: a rock moved, the rocks were replaced or switched on or off.
	solid_map_dirty: bool,
	reset_wetness: bool,
	enabled: bool,
}

impl RockRenderer {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, descriptors: &GlobalDescriptors, water_resolution: u32) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			resources: RockResources::new(context, pool),
			pipelines: Pipelines {
				bake: make("rock_bake.comp"),
				surface_bake: make("rock_surface_bake.comp"),
				grid: make("rock_grid.comp"),
				solid_map: make("solid_map.comp"),
				wetness: make("rock_wetness.comp"),
			},
			water_resolution,
			pending_upload: None,
			instance_count: 0,
			baked: false,
			poses: PoseTracker::default(),
			solid_map_dirty: true,
			reset_wetness: true,
			enabled: false,
		}
	}

	/// Replaces the rock instances; uploaded at the start of the next frame.
	pub fn set_instances(&mut self, instances: &[RockInstance]) {
		self.instance_count = instances.len().min(MAX_INSTANCES) as u32;
		self.pending_upload = Some((gpu_layout::field_buffer_bytes(instances), true));
		self.reset_wetness = true;
		self.poses.forget();
		self.poses.observe(&instances[..self.instance_count as usize]);
		self.solid_map_dirty = true;
	}

	/// New poses (the physics uploads every rock every frame), uploaded at the start of the next
	/// frame. The wetness maps travel with the rocks; the solid map is rebuilt when the returned
	/// changes say so, the caller redraws the rocks' shadows where they moved.
	pub fn update_poses(&mut self, instances: &[RockInstance], refresh_static: bool) -> PoseChanges {
		self.instance_count = instances.len().min(MAX_INSTANCES) as u32;
		let refresh = refresh_static || self.pending_upload.as_ref().is_some_and(|(_, pending)| *pending);
		self.pending_upload = Some((gpu_layout::field_buffer_bytes(instances), refresh));
		let changes = self.poses.observe(&instances[..self.instance_count as usize]);
		self.solid_map_dirty |= changes.solids;
		changes
	}

	/// Upload, bake, grids and solid map. `enabled` mirrors `G.rock.w` for this frame.
	pub fn record_prepare(&mut self, dispatcher: &Dispatcher, variant: usize, enabled: bool) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		if let Some((bytes, _)) = self.pending_upload.take() {
			// The previous frame may still read the buffer (rocks move every frame while thrown).
			memory_barrier(context, command_buffer);
			unsafe {
				context.device.cmd_update_buffer(command_buffer, self.resources.field.buffer, 0, &bytes);
			}
			memory_barrier(context, command_buffer);
		}
		if !self.baked {
			let archetypes = ARCHETYPES.len().min(gpu_layout::MAX_ARCHETYPES) as u32;
			let tiles = resources::SDF_RESOLUTION / 4;
			let constants = push([archetypes as f32, 0.0, 0.0, 0.0], [0.0; 4]);
			dispatcher.compute_default(self.pipelines.bake, variant, &constants, [tiles, tiles, tiles * archetypes]);
			let surface_groups = resources::WETNESS_TILE / 8;
			dispatcher.compute_default(self.pipelines.surface_bake, variant, &constants, [surface_groups, surface_groups, archetypes]);
			self.baked = true;
		}
		if enabled != self.enabled {
			self.enabled = enabled;
			self.solid_map_dirty = true;
		}

		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.compute_default(self.pipelines.grid, variant, &none, [8, 8, 2]);
		// Rocks move, come to rest and are lifted: the solid map follows them whenever one did.
		// Resting rocks keep last frame's map; without rocks it is cleared once and left alone.
		if self.solid_map_dirty {
			let groups = self.water_resolution.div_ceil(8);
			dispatcher.compute_default(self.pipelines.solid_map, variant, &none, [groups, groups, 1]);
			self.solid_map_dirty = false;
		}
	}

	/// Wetness maps follow this frame's water. Run after the simulation.
	pub fn record_wetness(&mut self, dispatcher: &Dispatcher, variant: usize, dt: f32) {
		if self.instance_count == 0 || !self.enabled {
			return;
		}

		let reset = if self.reset_wetness { 1.0 } else { 0.0 };
		self.reset_wetness = false;
		let constants = push([dt, reset, DRYING_TIME_CONSTANT, 0.0], [0.0; 4]);
		let groups = resources::WETNESS_TILE / 8;
		dispatcher.compute_default(self.pipelines.wetness, variant, &constants, [groups, groups, self.instance_count]);
	}

	/// After the terrain was replaced: the sand under the rocks changed and the rocks are dry again.
	pub fn invalidate(&mut self) {
		self.solid_map_dirty = true;
		self.reset_wetness = true;
	}

	pub fn destroy(&self, context: &VulkanContext) {
		let pipelines = &self.pipelines;
		for pipeline in [pipelines.bake, pipelines.surface_bake, pipelines.grid, pipelines.solid_map, pipelines.wetness] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
		self.resources.destroy(context);
	}
}
