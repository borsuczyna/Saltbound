//! GPU resources of the ground cover (bindings 190-201, see shaders/common/ground_map.glsl,
//! shaders/common/ground_soil.glsl and shaders/litter/litter_common.glsl).

use ash::vk;

use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Buffer, Image, VulkanContext};
use crate::world::ground_cover::ground_map::GroundMap;
use crate::world::ground_cover::litter_kinds::MESH_COUNT;
use crate::world::ground_cover::litter_mesh::LitterMeshes;
use crate::world::ground_cover::pick::{FALL_SLOTS, WAKE_SLOTS};

use super::floor::FloorTextures;

/// Texels per side of the wash map (x washed share, y wrack).
pub const WASH_TEXELS: u32 = 512;
/// Instances one mesh may draw per frame; mirrors LITTER_MAX_PER_MESH.
pub const MAX_PER_MESH: u64 = 1024;
/// Bytes of a drawn instance: four vec4 (LITTER_INSTANCE_VEC4).
const INSTANCE_BYTES: u64 = 64;
/// Byte offsets in the LitterDraw buffer; mirror its std430 layout.
pub const ARGS_BYTES: u64 = MESH_COUNT as u64 * 16;
pub const DRIFT_OFFSET: u64 = ARGS_BYTES;
pub const PICK_OFFSET: u64 = DRIFT_OFFSET + 16;
pub const PICK_BYTES: u64 = 64;
/// The pieces whose ground was dug away this frame: a count, then three vec4 per piece.
pub const FALL_OFFSET: u64 = PICK_OFFSET + PICK_BYTES;
pub const FALL_BYTES: u64 = 16 + FALL_SLOTS as u64 * 48;
/// The branches near the player that are not bodies yet: a count, then three vec4 per branch.
pub const WAKE_OFFSET: u64 = FALL_OFFSET + FALL_BYTES;
pub const WAKE_BYTES: u64 = 16 + WAKE_SLOTS as u64 * 48;
/// What the CPU reads back every frame: the pick answer, the fallen pieces and the branches to wake.
pub const READBACK_OFFSET: u64 = PICK_OFFSET;
pub const READBACK_BYTES: u64 = PICK_BYTES + FALL_BYTES + WAKE_BYTES;
const INSTANCES_OFFSET: u64 = WAKE_OFFSET + WAKE_BYTES;
const DRAW_BYTES: u64 = INSTANCES_OFFSET + MESH_COUNT as u64 * MAX_PER_MESH * INSTANCE_BYTES;

pub struct GroundResources {
	/// RGBA8: soil, soil depth, canopy, palm nearness (binding 190).
	pub ground_map: Image,
	/// RGBA8: fine, woody, fronds, coconuts (binding 191).
	pub litter_map: Image,
	/// The soil tracer pair at the size of the main sand grid (bindings 192/193).
	pub soil: [Image; 2],
	/// RG16F wash map (bindings 194/195).
	pub wash: Image,
	/// GroundParams, written with every frame (binding 196).
	pub params: Buffer,
	/// LitterDraw: indirect draws, drift, pick, instances (binding 197).
	pub draw: Buffer,
	/// LitterMeshes (binding 198).
	pub meshes: Buffer,
	/// The indirect draw of every mesh with no instances: vertex count and first vertex.
	pub empty_args: Vec<[u32; 4]>,
	/// The photographed forest floor (bindings 199-201).
	pub floor: FloorTextures,
}

fn image(context: &VulkanContext, side: u32, format: vk::Format, usage: vk::ImageUsageFlags) -> Image {
	Image::new(context, &ImageDesc::new_2d(side, side, format, usage | vk::ImageUsageFlags::TRANSFER_DST))
}

impl GroundResources {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, sand_cells: u32, map_texels: u32) -> Self {
		use vk::ImageUsageFlags as Usage;
		let rgba8 = vk::Format::R8G8B8A8_UNORM;
		let ground_map = image(context, map_texels, rgba8, Usage::SAMPLED);
		let litter_map = image(context, map_texels, rgba8, Usage::SAMPLED);
		let soil = [0, 1].map(|_| image(context, sand_cells, vk::Format::R16_SFLOAT, Usage::SAMPLED | Usage::STORAGE));
		let wash = image(context, WASH_TEXELS, vk::Format::R16G16_SFLOAT, Usage::SAMPLED | Usage::STORAGE);
		let params = Buffer::device_local(
			context,
			super::params::PARAMS_BYTES as u64,
			vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
		);
		let draw = Buffer::device_local(
			context,
			DRAW_BYTES,
			vk::BufferUsageFlags::STORAGE_BUFFER
				| vk::BufferUsageFlags::INDIRECT_BUFFER
				| vk::BufferUsageFlags::TRANSFER_SRC
				| vk::BufferUsageFlags::TRANSFER_DST,
		);
		let built = LitterMeshes::build();
		let bytes = built.gpu_bytes();
		let meshes = Buffer::device_local(
			context,
			bytes.len() as u64,
			vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
		);
		let mut first = 0u32;
		let empty_args = built
			.meshes
			.iter()
			.map(|mesh| {
				let count = mesh.vertices.len() as u32;
				first += count;
				[count, 0, first - count, 0]
			})
			.collect();
		let floor = FloorTextures::new(context, pool);
		let resources = Self { ground_map, litter_map, soil, wash, params, draw, meshes, empty_args, floor };
		let staging = Buffer::host(context, bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC);
		staging.write(0, &bytes);
		submit_once(context, pool, |command_buffer| unsafe {
			for image in resources.images() {
				transition_image(context, command_buffer, image, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
			}
			let zero = vk::ClearColorValue { float32: [0.0; 4] };
			for image in resources.images() {
				context.device.cmd_clear_color_image(command_buffer, image.image, vk::ImageLayout::GENERAL, &zero, &[image.subresource_range()]);
			}
			let region = vk::BufferCopy::default().size(bytes.len() as u64);
			context.device.cmd_copy_buffer(command_buffer, staging.buffer, resources.meshes.buffer, &[region]);
			context.device.cmd_fill_buffer(command_buffer, resources.draw.buffer, 0, vk::WHOLE_SIZE, 0);
			context.device.cmd_fill_buffer(command_buffer, resources.params.buffer, 0, vk::WHOLE_SIZE, 0);
		});
		staging.destroy(context);
		resources
	}

	fn images(&self) -> [&Image; 5] {
		[&self.ground_map, &self.litter_map, &self.soil[0], &self.soil[1], &self.wash]
	}

	/// Uploads the ground map of a new island; the water has washed nothing away yet.
	pub fn set_ground(&self, context: &VulkanContext, pool: vk::CommandPool, map: &GroundMap) {
		let texels = map.resolution * map.resolution;
		let mut bytes = Vec::with_capacity(texels * 8);
		bytes.extend(map.ground.iter().flatten());
		bytes.extend(map.litter.iter().flatten());
		let staging = Buffer::host(context, bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC);
		staging.write(0, &bytes);
		let side = map.resolution as u32;
		submit_once(context, pool, |command_buffer| unsafe {
			for (index, image) in [&self.ground_map, &self.litter_map].into_iter().enumerate() {
				let region = vk::BufferImageCopy::default()
					.buffer_offset((index * texels * 4) as u64)
					.image_subresource(
						vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1),
					)
					.image_extent(vk::Extent3D { width: side, height: side, depth: 1 });
				context.device.cmd_copy_buffer_to_image(command_buffer, staging.buffer, image.image, vk::ImageLayout::GENERAL, &[region]);
			}
			let zero = vk::ClearColorValue { float32: [0.0; 4] };
			context.device.cmd_clear_color_image(command_buffer, self.wash.image, vk::ImageLayout::GENERAL, &zero, &[self.wash.subresource_range()]);
			context.device.cmd_fill_buffer(command_buffer, self.draw.buffer, DRIFT_OFFSET, 16, 0);
		});
		staging.destroy(context);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in self.images() {
			image.destroy(context);
		}
		self.params.destroy(context);
		self.draw.destroy(context);
		self.meshes.destroy(context);
		self.floor.destroy(context);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The offsets of the std430 block LitterDraw in shaders/litter/litter_common.glsl.
	#[test]
	fn draw_buffer_matches_the_shader_layout() {
		assert_eq!(ARGS_BYTES, 89 * 16);
		assert_eq!(DRIFT_OFFSET, ARGS_BYTES);
		assert_eq!(PICK_OFFSET, DRIFT_OFFSET + 16);
		assert_eq!(FALL_OFFSET, PICK_OFFSET + 64);
		assert_eq!(WAKE_OFFSET, FALL_OFFSET + 16 + 8 * 48);
		assert_eq!(INSTANCES_OFFSET % 16, 0);
		assert_eq!(INSTANCES_OFFSET, WAKE_OFFSET + 16 + 24 * 48);
		assert!(super::super::params::PARAMS_BYTES <= 65536, "GroundParams is written with vkCmdUpdateBuffer");
	}
}
