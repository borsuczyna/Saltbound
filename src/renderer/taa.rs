//! Temporal anti-aliasing of the whole scene: Halton sub-pixel jitter, the HDR history resolve
//! and a sharpening pass for display.
//!
//! The jitter is written into `Globals.misc.yz` (NDC) and taken by every raster pass and every
//! traced surface (`shaders/common/screen_jitter.glsl`). The resolve runs after the water pass and
//! before bloom and tone mapping, blending in a tone-mapped space (`shaders/taa/taa_color.glsl`):
//! everything after it (bloom, exposure, tone mapping, grading, dithering) works on the resolved
//! image per pixel or as a wide blur, so the displayed image stays anti-aliased. The crosshair and
//! Dear ImGui are drawn after it and stay sharp.

use ash::vk;

use super::targets::RenderTargets;
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::{memory_barrier, transition_image};
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Image, VulkanContext};

/// Length of the repeating jitter sequence.
const JITTER_SEQUENCE: u32 = 16;
/// History weight when nothing moves (higher = steadier, slower to converge).
const STATIC_HISTORY_WEIGHT: f32 = 0.93;
/// History weight in fast camera motion (lower = less blur, more aliasing while moving).
const MOVING_HISTORY_WEIGHT: f32 = 0.8;
const SHARPEN_STRENGTH: f32 = 0.35;

pub struct Taa {
	resolve: vk::Pipeline,
	sharpen: vk::Pipeline,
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
			sharpen: create_compute_pipeline(context, pipeline_layout, "taa_sharpen.comp"),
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

	/// Records depth copy, resolve, history copy, sharpening and copy-back. Input `scene_color`,
	/// output `scene_color`; the history keeps the unsharpened resolve.
	pub fn record(&mut self, dispatcher: &Dispatcher, variant: usize, targets: &RenderTargets) {
		if !self.enabled {
			return;
		}
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		let groups = [targets.width.div_ceil(8), targets.height.div_ceil(8), 1];
		dispatcher.gpu_timed("depth_copy", || copy_depth_after_water(context, command_buffer, targets));

		let resolve = push(
			[self.history_valid as u32 as f32, STATIC_HISTORY_WEIGHT, MOVING_HISTORY_WEIGHT, 0.0],
			[0.0; 4],
		);
		dispatcher.gpu_timed("resolve", || dispatcher.compute_default(self.resolve, variant, &resolve, groups));
		dispatcher.gpu_timed("history_copy", || copy_general(context, command_buffer, &targets.taa_history_next, &targets.taa_history));

		let sharpen = push([SHARPEN_STRENGTH, 0.0, 0.0, 0.0], [0.0; 4]);
		dispatcher.gpu_timed("sharpen", || {
			memory_barrier(context, command_buffer);
			dispatcher.compute_default(self.sharpen, variant, &sharpen, groups);
		});
		dispatcher.gpu_timed("output_copy", || {
			copy_general(context, command_buffer, &targets.taa_output, &targets.scene_color);
			memory_barrier(context, command_buffer);
		});
		self.history_valid = true;
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in [self.resolve, self.sharpen] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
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
