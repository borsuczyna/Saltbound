//! GPU mip chain generation by a blit chain (2x2 box filter via linear blits).
//! Images stay in `GENERAL` layout; a memory barrier separates each level.

use ash::vk;

use super::commands::memory_barrier;
use super::context::VulkanContext;
use super::image::Image;

/// Number of levels of a full mip chain for a square-ish extent.
pub fn full_mip_count(width: u32, height: u32) -> u32 {
	32 - width.max(height).max(1).leading_zeros()
}

fn level_extent(size: u32, level: u32) -> i32 {
	(size >> level).max(1) as i32
}

fn layer_range(image: &Image, level: u32) -> vk::ImageSubresourceLayers {
	vk::ImageSubresourceLayers {
		aspect_mask: image.aspect,
		mip_level: level,
		base_array_layer: 0,
		layer_count: image.layers,
	}
}

/// Fills mip levels 1.. of `image` from level 0. The image needs TRANSFER_SRC | TRANSFER_DST usage.
/// Level 0 writes must be visible (a barrier is recorded first).
pub fn generate_mips(context: &VulkanContext, command_buffer: vk::CommandBuffer, image: &Image) {
	memory_barrier(context, command_buffer);
	for level in 1..image.mip_levels {
		let source_end = vk::Offset3D {
			x: level_extent(image.width, level - 1),
			y: level_extent(image.height, level - 1),
			z: 1,
		};
		let destination_end = vk::Offset3D {
			x: level_extent(image.width, level),
			y: level_extent(image.height, level),
			z: 1,
		};
		let region = vk::ImageBlit::default()
			.src_subresource(layer_range(image, level - 1))
			.src_offsets([vk::Offset3D::default(), source_end])
			.dst_subresource(layer_range(image, level))
			.dst_offsets([vk::Offset3D::default(), destination_end]);
		unsafe {
			context.device.cmd_blit_image(
				command_buffer,
				image.image,
				vk::ImageLayout::GENERAL,
				image.image,
				vk::ImageLayout::GENERAL,
				&[region],
				vk::Filter::LINEAR,
			);
		}
		memory_barrier(context, command_buffer);
	}
}
