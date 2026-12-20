//! GPU buffers and images of the rock field (bindings 120-123, 126-127, see rock_field.glsl, and
//! 215, see rock_surface.glsl).
//! The rocks' footprint on the water grid is the solid map of the simulation (`solid_map.comp`).

use ash::vk;

use super::gpu_layout::{FIELD_BUFFER_SIZE, MAX_ARCHETYPES};
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Buffer, Image, VulkanContext};

/// Distance atlas: 4 x 2 tiles of 128^3 voxels.
pub const SDF_RESOLUTION: u32 = 128;
pub const SDF_ATLAS_TILES: [u32; 2] = [4, 2];
/// Wetness atlas: 8 x 8 tiles of 64^2 texels.
pub const WETNESS_TILE: u32 = 64;
pub const WETNESS_TILES_PER_ROW: u32 = 8;
/// Two 64 x 64 grids of 64-bit masks.
const GRID_BUFFER_SIZE: u64 = 2 * 64 * 64 * 8;
/// Per archetype one wetness tile of baked surface texels, two vec4 each (rock_surface.glsl).
const SURFACE_BUFFER_SIZE: u64 = (MAX_ARCHETYPES as u64) * (WETNESS_TILE as u64 * WETNESS_TILE as u64) * 2 * 16;

pub struct RockResources {
	/// Archetypes and instances (binding 120), written with vkCmdUpdateBuffer.
	pub field: Buffer,
	/// World and sun acceleration grids (binding 121).
	pub grids: Buffer,
	/// Surface point and normal of every archetype per wetness texel (binding 215), baked once.
	pub surface: Buffer,
	pub sdf_atlas: Image,
	pub wetness: Image,
}

impl RockResources {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool) -> Self {
		let usage = vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST;
		let storage_buffer = |size: u64| {
			Buffer::device_local(context, size, vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST)
		};
		let atlas = ImageDesc {
			width: SDF_RESOLUTION * SDF_ATLAS_TILES[0],
			height: SDF_RESOLUTION * SDF_ATLAS_TILES[1],
			depth: SDF_RESOLUTION,
			layers: 1,
			format: vk::Format::R16_SFLOAT,
			usage,
			mip_levels: 1,
		};
		let wetness_size = WETNESS_TILE * WETNESS_TILES_PER_ROW;

		let resources = Self {
			field: storage_buffer(FIELD_BUFFER_SIZE as u64),
			grids: storage_buffer(GRID_BUFFER_SIZE),
			surface: storage_buffer(SURFACE_BUFFER_SIZE),
			sdf_atlas: Image::new(context, &atlas),
			wetness: Image::new(context, &ImageDesc::new_2d(wetness_size, wetness_size, vk::Format::R32_SFLOAT, usage)),
		};
		resources.initialise(context, pool);
		resources
	}

	fn images(&self) -> [&Image; 2] {
		[&self.sdf_atlas, &self.wetness]
	}

	/// Moves every image to GENERAL and clears images and buffers to "no rock".
	fn initialise(&self, context: &VulkanContext, pool: vk::CommandPool) {
		submit_once(context, pool, |command_buffer| unsafe {
			let device = &context.device;
			for image in self.images() {
				transition_image(context, command_buffer, image, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
			}
			let far = vk::ClearColorValue { float32: [4.0, 0.0, 0.0, 0.0] };
			let dry = vk::ClearColorValue { float32: [0.0; 4] };
			for (image, value) in [(&self.sdf_atlas, far), (&self.wetness, dry)] {
				device.cmd_clear_color_image(command_buffer, image.image, vk::ImageLayout::GENERAL, &value, &[image.subresource_range()]);
			}
			device.cmd_fill_buffer(command_buffer, self.field.buffer, 0, vk::WHOLE_SIZE, 0);
			device.cmd_fill_buffer(command_buffer, self.grids.buffer, 0, vk::WHOLE_SIZE, 0);
			device.cmd_fill_buffer(command_buffer, self.surface.buffer, 0, vk::WHOLE_SIZE, 0);
		});
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in self.images() {
			image.destroy(context);
		}
		self.field.destroy(context);
		self.grids.destroy(context);
		self.surface.destroy(context);
	}
}
