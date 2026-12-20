//! Screen-space ambient occlusion (`screen_ao.comp`) for relief finer than the global
//! illumination clipmap. It scales only the indirect light the opaque pass wrote into the
//! ambient target, in place in the HDR image, before the water pass refracts the scene.

use ash::vk;

use super::targets::RenderTargets;
use crate::config::ScreenAoSettings;
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::transition_image;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

const WORKGROUP_SIZE: u32 = 8;
const GOLDEN_RATIO_FRACTION: f32 = 0.618_034;

pub struct ScreenAo {
	pipeline: vk::Pipeline,
	settings: Option<ScreenAoSettings>,
	frame_index: u32,
}

impl ScreenAo {
	pub fn new(context: &VulkanContext, pipeline_layout: vk::PipelineLayout, settings: Option<ScreenAoSettings>) -> Self {
		let pipeline = create_compute_pipeline(context, pipeline_layout, "screen_ao.comp");
		Self { pipeline, settings, frame_index: 0 }
	}

	/// World radius in metres when the pass runs this frame, else 0.
	pub fn radius(&self, requested: bool) -> f32 {
		match (requested, self.settings) {
			(true, Some(settings)) => settings.radius,
			_ => 0.0,
		}
	}

	/// Expects the opaque depth in `scene_depth` and the HDR image as a colour attachment.
	pub fn record(&mut self, dispatcher: &Dispatcher, variant: usize, targets: &RenderTargets) {
		let Some(settings) = self.settings else { return };
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		self.frame_index = self.frame_index.wrapping_add(1);
		let rotation = (self.frame_index as f32 * GOLDEN_RATIO_FRACTION).fract();
		let constants = push([settings.slices as f32, settings.steps as f32, settings.radius, rotation], [0.0; 4]);
		let groups = [targets.width.div_ceil(WORKGROUP_SIZE), targets.height.div_ceil(WORKGROUP_SIZE), 1];

		use vk::ImageLayout as Layout;
		transition_image(context, command_buffer, &targets.hdr, Layout::COLOR_ATTACHMENT_OPTIMAL, Layout::GENERAL);
		dispatcher.compute_default(self.pipeline, variant, &constants, groups);
		transition_image(context, command_buffer, &targets.hdr, Layout::GENERAL, Layout::COLOR_ATTACHMENT_OPTIMAL);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe { context.device.destroy_pipeline(self.pipeline, None) };
	}
}
