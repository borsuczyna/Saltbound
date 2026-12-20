//! GPU side of the rock field.
//!
//! Per frame, before the simulation (`record_prepare`):
//! 1. pending instance data is copied into the field buffer (vkCmdUpdateBuffer),
//! 2. on the first upload the archetypes are baked into the distance atlas (`rock_bake.comp`),
//! 3. the world and sun acceleration grids are rebuilt (`rock_grid.comp`, the sun moves),
//! 4. after an upload the rock heights are rasterised into the sim grid (`rock_height_map.comp`),
//!    which the shallow-water solver reads as an obstacle bed.
//!
//! After the simulation (`record_wetness`) the per-rock wetness maps follow the water
//! (`rock_wetness.comp`). Drawing happens in the opaque pass (`scene.rs`, rock_field.vert/frag).

mod gpu_layout;
mod resources;

use ash::vk;

use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;
use crate::world::rocks::archetypes::ARCHETYPES;
use crate::world::rocks::RockInstance;

pub use gpu_layout::MAX_INSTANCES;
pub use resources::RockResources;

/// Vertices of one proxy box (rock_field.vert).
pub const PROXY_VERTICES: u32 = 36;
/// Seconds for the water film on a rock to evaporate to 1/e.
const DRYING_TIME_CONSTANT: f32 = 14.0;

struct Pipelines {
	bake: vk::Pipeline,
	grid: vk::Pipeline,
	height_map: vk::Pipeline,
	wetness: vk::Pipeline,
}

pub struct RockRenderer {
	pub resources: RockResources,
	pipelines: Pipelines,
	sim_resolution: u32,
	/// Field buffer bytes to upload, and whether the static rock data (height map) must refresh.
	pending_upload: Option<(Vec<u8>, bool)>,
	instance_count: u32,
	baked: bool,
	height_map_dirty: bool,
	reset_wetness: bool,
	enabled: bool,
}

impl RockRenderer {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, descriptors: &GlobalDescriptors, sim_resolution: u32) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			resources: RockResources::new(context, pool, sim_resolution),
			pipelines: Pipelines {
				bake: make("rock_bake.comp"),
				grid: make("rock_grid.comp"),
				height_map: make("rock_height_map.comp"),
				wetness: make("rock_wetness.comp"),
			},
			sim_resolution,
			pending_upload: None,
			instance_count: 0,
			baked: false,
			height_map_dirty: true,
			reset_wetness: true,
			enabled: false,
		}
	}

	/// Replaces the rock instances; uploaded at the start of the next frame.
	pub fn set_instances(&mut self, instances: &[RockInstance]) {
		self.instance_count = instances.len().min(MAX_INSTANCES) as u32;
		self.pending_upload = Some((gpu_layout::field_buffer_bytes(instances), true));
		self.reset_wetness = true;
	}

	/// Rocks moved (held, thrown, rolling): new poses, uploaded at the start of the next frame.
	/// The wetness maps travel with the rocks; the height map follows only when `refresh_static`
	/// (a rock came to rest or left its place), not on every frame of a flight.
	pub fn update_instances(&mut self, instances: &[RockInstance], refresh_static: bool) {
		self.instance_count = instances.len().min(MAX_INSTANCES) as u32;
		let refresh = refresh_static || self.pending_upload.as_ref().is_some_and(|(_, pending)| *pending);
		self.pending_upload = Some((gpu_layout::field_buffer_bytes(instances), refresh));
	}

	/// Upload, bake, grids and height map. `enabled` mirrors `G.rock.w` for this frame.
	pub fn record_prepare(&mut self, dispatcher: &Dispatcher, variant: usize, enabled: bool) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		if let Some((bytes, refresh_static)) = self.pending_upload.take() {
			// The previous frame may still read the buffer (rocks move every frame while thrown).
			memory_barrier(context, command_buffer);
			unsafe {
				context.device.cmd_update_buffer(command_buffer, self.resources.field.buffer, 0, &bytes);
			}
			memory_barrier(context, command_buffer);
			self.height_map_dirty |= refresh_static;
		}
		if !self.baked {
			let archetypes = ARCHETYPES.len().min(gpu_layout::MAX_ARCHETYPES) as u32;
			let tiles = resources::SDF_RESOLUTION / 4;
			let constants = push([archetypes as f32, 0.0, 0.0, 0.0], [0.0; 4]);
			dispatcher.compute_default(self.pipelines.bake, variant, &constants, [tiles, tiles, tiles * archetypes]);
			self.baked = true;
		}
		if enabled != self.enabled {
			self.enabled = enabled;
			self.height_map_dirty = true;
		}

		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.compute_default(self.pipelines.grid, variant, &none, [8, 8, 2]);
		if self.height_map_dirty {
			let groups = self.sim_resolution.div_ceil(8);
			dispatcher.compute_default(self.pipelines.height_map, variant, &none, [groups, groups, 1]);
			self.height_map_dirty = false;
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
		self.height_map_dirty = true;
		self.reset_wetness = true;
	}

	pub fn destroy(&self, context: &VulkanContext) {
		let pipelines = &self.pipelines;
		for pipeline in [pipelines.bake, pipelines.grid, pipelines.height_map, pipelines.wetness] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
		self.resources.destroy(context);
	}
}
