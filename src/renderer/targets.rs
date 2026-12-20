//! Window-size render targets (recreated on resize).

use ash::vk;

use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Image, VulkanContext};

pub const HDR_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
pub const DEPTH_FORMAT: vk::Format = vk::Format::D32_SFLOAT;

pub struct RenderTargets {
	pub width: u32,
	pub height: u32,
	pub hdr: Image,
	/// Indirect light (rgb) and albedo luminance (a) of the opaque pass; kept in `GENERAL`.
	pub ambient: Image,
	pub depth: Image,
	/// Sampled copy of `hdr` (refraction input and post-processing input).
	pub scene_color: Image,
	/// Sampled copy of `depth` taken before the water pass.
	pub scene_depth: Image,
	pub post_a: Image,
	pub post_b: Image,
	// ---- A5 ---- temporal anti-aliasing resources
	/// Previous resolved HDR colour (rgb) and linear depth (a).
	pub taa_history: Image,
	/// Resolve output that becomes the next frame's history.
	pub taa_history_next: Image,
	/// Sampled copy of `depth` taken after the water pass.
	pub taa_depth: Image,
	/// Sharpened resolve copied back into `scene_color`.
	pub taa_output: Image,
	// ---- /A5 ----
}

impl RenderTargets {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, width: u32, height: u32) -> Self {
		let color_usage = vk::ImageUsageFlags::COLOR_ATTACHMENT
			| vk::ImageUsageFlags::TRANSFER_SRC
			| vk::ImageUsageFlags::SAMPLED;
		// Storage: screen-space ambient occlusion rewrites the opaque scene in place.
		let hdr = Image::new(
			context,
			&ImageDesc::new_2d(width, height, HDR_FORMAT, color_usage | vk::ImageUsageFlags::STORAGE),
		);
		let ambient_usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
		let ambient = Image::new(context, &ImageDesc::new_2d(width, height, HDR_FORMAT, ambient_usage));
		let depth = Image::new(
			context,
			&ImageDesc::new_2d(
				width,
				height,
				DEPTH_FORMAT,
				vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
			),
		);
		let scene_color = Image::new(
			context,
			&ImageDesc::new_2d(
				width,
				height,
				HDR_FORMAT,
				vk::ImageUsageFlags::SAMPLED
					| vk::ImageUsageFlags::TRANSFER_DST
					| vk::ImageUsageFlags::STORAGE,
			),
		);
		let scene_depth = Image::new(
			context,
			&ImageDesc::new_2d(
				width,
				height,
				DEPTH_FORMAT,
				vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
			),
		);
		let post_usage = vk::ImageUsageFlags::STORAGE
			| vk::ImageUsageFlags::SAMPLED
			| vk::ImageUsageFlags::TRANSFER_SRC
			| vk::ImageUsageFlags::TRANSFER_DST;
		let post_a = Image::new(context, &ImageDesc::new_2d(width, height, HDR_FORMAT, post_usage | vk::ImageUsageFlags::COLOR_ATTACHMENT));
		let post_b = Image::new(context, &ImageDesc::new_2d(width, height, HDR_FORMAT, post_usage));

		// ---- A5 ----
		let taa_history = Image::new(context, &ImageDesc::new_2d(width, height, HDR_FORMAT, post_usage));
		let taa_history_next = Image::new(context, &ImageDesc::new_2d(width, height, HDR_FORMAT, post_usage));
		let taa_output = Image::new(context, &ImageDesc::new_2d(width, height, HDR_FORMAT, post_usage));
		let taa_depth = Image::new(
			context,
			&ImageDesc::new_2d(
				width,
				height,
				DEPTH_FORMAT,
				vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
			),
		);
		// ---- /A5 ----

		submit_once(context, pool, |command_buffer| {
			let general = vk::ImageLayout::GENERAL;
			let undefined = vk::ImageLayout::UNDEFINED;
			for image in [&scene_color, &ambient, &post_a, &post_b, &taa_history, &taa_history_next, &taa_output] {
				transition_image(context, command_buffer, image, undefined, general);
			}
			transition_image(context, command_buffer, &hdr, undefined, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
			transition_image(
				context,
				command_buffer,
				&depth,
				undefined,
				vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
			);
			transition_image(
				context,
				command_buffer,
				&scene_depth,
				undefined,
				vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
			);
			transition_image(
				context,
				command_buffer,
				&taa_depth,
				undefined,
				vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
			);
		});
		Self {
			width,
			height,
			hdr,
			ambient,
			depth,
			scene_color,
			scene_depth,
			post_a,
			post_b,
			taa_history,
			taa_history_next,
			taa_depth,
			taa_output,
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in [
			&self.hdr,
			&self.ambient,
			&self.depth,
			&self.scene_color,
			&self.scene_depth,
			&self.post_a,
			&self.post_b,
			&self.taa_history,
			&self.taa_history_next,
			&self.taa_depth,
			&self.taa_output,
		] {
			image.destroy(context);
		}
	}
}
