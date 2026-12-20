//! Dear ImGui draws into the final composite so it bypasses exposure and TAA.
use ash::vk;
use imgui_rs_vulkan_renderer::{DynamicRendering, Options, Renderer as Backend};
use super::{Renderer, frame_sync::FRAMES_IN_FLIGHT, targets::HDR_FORMAT};
use crate::vulkan::{Image, VulkanContext};

impl Renderer {
	pub fn init_overlay(&mut self, gui: &mut imgui::Context) {
		let ctx = &self.context;
		self.overlay = Some(Backend::with_default_allocator(
			&ctx.instance, ctx.physical_device, ctx.device.clone(), ctx.queue, self.pool,
			DynamicRendering { color_attachment_format: HDR_FORMAT, depth_attachment_format: None },
			gui, Some(Options { in_flight_frames: FRAMES_IN_FLIGHT, ..Default::default() }),
		).expect("initialize Dear ImGui renderer"));
	}
}

pub fn draw(ctx: &VulkanContext, cmd: vk::CommandBuffer, image: &Image, backend: &mut Backend, data: &imgui::DrawData) {
	if data.total_vtx_count == 0 { return; }
	let colors = [vk::RenderingAttachmentInfo::default()
		.image_view(image.view).image_layout(vk::ImageLayout::GENERAL)
		.load_op(vk::AttachmentLoadOp::LOAD).store_op(vk::AttachmentStoreOp::STORE)];
	let info = vk::RenderingInfo::default().color_attachments(&colors).layer_count(1)
		.render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: image.width, height: image.height } });
	unsafe { ctx.device.cmd_begin_rendering(cmd, &info) };
	backend.cmd_draw(cmd, data).expect("record Dear ImGui");
	unsafe { ctx.device.cmd_end_rendering(cmd) };
	crate::vulkan::commands::memory_barrier(ctx,cmd);
}
