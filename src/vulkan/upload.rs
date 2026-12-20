//! Staging uploads (startup only; blocks until the copy completes).

use ash::vk;

use super::buffer::Buffer;
use super::commands::submit_once;
use super::context::VulkanContext;
use super::image::Image;

/// Creates a device-local buffer initialised with `bytes`.
#[track_caller]
pub fn device_buffer_with_data(
	context: &VulkanContext,
	pool: vk::CommandPool,
	bytes: &[u8],
	usage: vk::BufferUsageFlags,
) -> Buffer {
	let staging = Buffer::host(context, bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC);
	staging.write(0, bytes);
	let target = Buffer::device_local(
		context,
		bytes.len() as u64,
		usage | vk::BufferUsageFlags::TRANSFER_DST,
	);
	submit_once(context, pool, |command_buffer| unsafe {
		let region = vk::BufferCopy::default().size(bytes.len() as u64);
		context.device.cmd_copy_buffer(command_buffer, staging.buffer, target.buffer, &[region]);
	});
	staging.destroy(context);
	target
}

/// Fills a 2D image (already in GENERAL layout) with tightly packed texel bytes.
pub fn fill_image(
	context: &VulkanContext,
	pool: vk::CommandPool,
	image: &Image,
	bytes: &[u8],
) {
	let staging = Buffer::host(context, bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC);
	staging.write(0, bytes);
	submit_once(context, pool, |command_buffer| unsafe {
		let region = vk::BufferImageCopy::default()
			.image_subresource(vk::ImageSubresourceLayers {
				aspect_mask: vk::ImageAspectFlags::COLOR,
				mip_level: 0,
				base_array_layer: 0,
				layer_count: 1,
			})
			.image_extent(vk::Extent3D { width: image.width, height: image.height, depth: 1 });
		context.device.cmd_copy_buffer_to_image(
			command_buffer,
			staging.buffer,
			image.image,
			vk::ImageLayout::GENERAL,
			&[region],
		);
	});
	staging.destroy(context);
}
