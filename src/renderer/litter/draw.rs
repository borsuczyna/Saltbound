//! Draws the litter meshes into the opaque targets, after the opaque pass: one indirect draw per
//! mesh, with the instance counts the cull wrote on the GPU.

use ash::vk;

use super::resources::GroundResources;
use crate::renderer::targets::{RenderTargets, DEPTH_FORMAT, HDR_FORMAT};
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::pipeline::{create_graphics_pipeline, GraphicsDesc};
use crate::vulkan::VulkanContext;
use crate::world::ground_cover::litter_kinds::MESH_COUNT;

pub fn create_pipeline(context: &VulkanContext, layout: vk::PipelineLayout) -> vk::Pipeline {
	let colors = [HDR_FORMAT, HDR_FORMAT];
	create_graphics_pipeline(
		context,
		layout,
		&GraphicsDesc::new("litter.vert", "litter.frag", &colors).with_depth(DEPTH_FORMAT, true, true),
	)
}

pub fn record(dispatcher: &Dispatcher, pipeline: vk::Pipeline, resources: &GroundResources, targets: &RenderTargets, variant: usize) {
	let context = dispatcher.context;
	let command_buffer = dispatcher.command_buffer;
	let load = |view: vk::ImageView, layout: vk::ImageLayout| {
		vk::RenderingAttachmentInfo::default()
			.image_view(view)
			.image_layout(layout)
			.load_op(vk::AttachmentLoadOp::LOAD)
			.store_op(vk::AttachmentStoreOp::STORE)
	};
	let colors = [
		load(targets.hdr.view, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
		load(targets.ambient.view, vk::ImageLayout::GENERAL),
	];
	let depth = load(targets.depth.view, vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL);
	let extent = vk::Extent2D { width: targets.width, height: targets.height };
	let info = vk::RenderingInfo::default()
		.render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent })
		.layer_count(1)
		.color_attachments(&colors)
		.depth_attachment(&depth);
	unsafe {
		context.device.cmd_begin_rendering(command_buffer, &info);
		let viewport = vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 };
		context.device.cmd_set_viewport(command_buffer, 0, &[viewport]);
		context.device.cmd_set_scissor(command_buffer, 0, &[vk::Rect2D { offset: vk::Offset2D::default(), extent }]);
	}
	for mesh in 0..MESH_COUNT {
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, pipeline, variant, &push([mesh as f32, 0.0, 0.0, 0.0], [0.0; 4]));
		unsafe { context.device.cmd_draw_indirect(command_buffer, resources.draw.buffer, mesh as u64 * 16, 1, 16) };
	}
	unsafe { context.device.cmd_end_rendering(command_buffer) };
}
