//! Temporal anti-aliasing: Halton sub-pixel jitter plus the HDR history resolve pass.
//!
//! The jitter is written into `Globals.misc.yz` (NDC) and applied by the geometry vertex
//! shaders. The resolve runs after the water pass and before bloom / tone mapping.

use ash::vk;

use super::targets::RenderTargets;
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::{memory_barrier, transition_image};
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Image, VulkanContext};

/// Length of the repeating jitter sequence.
const JITTER_SEQUENCE: u32 = 16;
/// History weight when nothing moves (higher = steadier, slower to converge).
const STATIC_HISTORY_WEIGHT: f32 = 0.92;
const SHARPEN_STRENGTH: f32 = 0.5;

pub struct Taa {
	resolve: vk::Pipeline,
	pub enabled: bool,
	history_valid: bool,
}

/// Radical-inverse (Halton) value of `index` in the given base, in [0, 1).
fn halton(mut index: u32, base: u32) -> f32 {
	let mut fraction = 1.0;
	let mut result = 0.0;
	while index > 0 {
		fraction /= base as f32;
		result += fraction * (index % base) as f32;
		index /= base;
	}
	result
}

/// Test hook: `SALTBOUND_TAA_SWAY=<degrees>` yaws the view back and forth so reprojection,
/// disocclusion and ghosting can be inspected in deterministic screenshots.
pub fn swayed_view(view: glam::Mat4, frame: u32) -> glam::Mat4 {
	let amplitude: f32 = match std::env::var("SALTBOUND_TAA_SWAY").ok().and_then(|text| text.parse().ok()) {
		Some(degrees) => degrees,
		None => return view,
	};
	let angle = amplitude.to_radians() * (frame as f32 * 0.09).sin();
	glam::Mat4::from_rotation_y(angle) * view
}

/// `--no-taa` or `SALTBOUND_TAA=0` turns the whole feature off for A/B comparison.
fn enabled_from_environment() -> bool {
	let disabled_by_variable = std::env::var("SALTBOUND_TAA").map(|value| value == "0").unwrap_or(false);
	let disabled_by_flag = std::env::args().any(|argument| argument == "--no-taa");
	!(disabled_by_variable || disabled_by_flag)
}

impl Taa {
	pub fn new(context: &VulkanContext, pipeline_layout: vk::PipelineLayout) -> Self {
		Self {
			resolve: create_compute_pipeline(context, pipeline_layout, "taa_resolve.comp"),
			enabled: enabled_from_environment(),
			history_valid: false,
		}
	}

	/// Forgets the accumulated history (resize, first frame).
	pub fn invalidate_history(&mut self) {
		self.history_valid = false;
	}

	/// Jitter of frame `frame` in NDC units; zero when TAA is disabled.
	pub fn jitter_ndc(&self, frame: u32, width: u32, height: u32) -> [f32; 2] {
		if !self.enabled {
			return [0.0, 0.0];
		}
		let index = frame % JITTER_SEQUENCE + 1;
		let pixel_x = halton(index, 2) - 0.5;
		let pixel_y = halton(index, 3) - 0.5;
		[2.0 * pixel_x / width as f32, 2.0 * pixel_y / height as f32]
	}

	/// Records depth copy, resolve and copy-back. Input `scene_color`, output `scene_color`.
	pub fn record(&mut self, dispatcher: &Dispatcher, variant: usize, targets: &RenderTargets) {
		if !self.enabled {
			return;
		}
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		copy_depth_after_water(context, command_buffer, targets);

		let constants = push(
			[self.history_valid as u32 as f32, SHARPEN_STRENGTH, STATIC_HISTORY_WEIGHT, 0.0],
			[0.0; 4],
		);
		let groups = [targets.width.div_ceil(8), targets.height.div_ceil(8), 1];
		dispatcher.compute_default(self.resolve, variant, &constants, groups);

		copy_general(context, command_buffer, &targets.taa_output, &targets.scene_color);
		copy_general(context, command_buffer, &targets.taa_history_next, &targets.taa_history);
		memory_barrier(context, command_buffer);
		self.history_valid = true;
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe { context.device.destroy_pipeline(self.resolve, None) };
	}
}

/// Copies the final depth (after water) into the sampled TAA depth image.
fn copy_depth_after_water(context: &VulkanContext, command_buffer: vk::CommandBuffer, targets: &RenderTargets) {
	use vk::ImageLayout as Layout;
	transition_image(context, command_buffer, &targets.depth, Layout::DEPTH_ATTACHMENT_OPTIMAL, Layout::TRANSFER_SRC_OPTIMAL);
	transition_image(context, command_buffer, &targets.taa_depth, Layout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, Layout::TRANSFER_DST_OPTIMAL);
	copy_image(
		context,
		command_buffer,
		&targets.depth,
		Layout::TRANSFER_SRC_OPTIMAL,
		&targets.taa_depth,
		Layout::TRANSFER_DST_OPTIMAL,
	);
	transition_image(context, command_buffer, &targets.depth, Layout::TRANSFER_SRC_OPTIMAL, Layout::DEPTH_ATTACHMENT_OPTIMAL);
	transition_image(context, command_buffer, &targets.taa_depth, Layout::TRANSFER_DST_OPTIMAL, Layout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
}

/// Copy between two images that both live in `GENERAL` layout.
fn copy_general(context: &VulkanContext, command_buffer: vk::CommandBuffer, source: &Image, target: &Image) {
	memory_barrier(context, command_buffer);
	copy_image(context, command_buffer, source, vk::ImageLayout::GENERAL, target, vk::ImageLayout::GENERAL);
}

fn copy_image(
	context: &VulkanContext,
	command_buffer: vk::CommandBuffer,
	source: &Image,
	source_layout: vk::ImageLayout,
	target: &Image,
	target_layout: vk::ImageLayout,
) {
	let layers = vk::ImageSubresourceLayers {
		aspect_mask: source.aspect,
		mip_level: 0,
		base_array_layer: 0,
		layer_count: 1,
	};
	let region = vk::ImageCopy::default()
		.src_subresource(layers)
		.dst_subresource(layers)
		.extent(vk::Extent3D { width: source.width, height: source.height, depth: 1 });
	unsafe {
		context.device.cmd_copy_image(command_buffer, source.image, source_layout, target.image, target_layout, &[region]);
	}
}
