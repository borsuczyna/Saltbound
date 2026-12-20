//! Post-processing chain: luminance metering, bloom, tone mapping and HUD.

use ash::vk;

use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{descriptors::GlobalDescriptors, VulkanContext};

const BLOOM_LEVELS: u32 = 5;

pub struct PostSettings {
	pub bloom_intensity: f32,
	pub tonemapper: f32,
	pub vignette: f32,
	pub hud_dim: bool,
	pub show_hud: bool,
}

pub struct PostPipelines {
	luminance: vk::Pipeline,
	downsample: vk::Pipeline,
	blur: vk::Pipeline,
	upsample: vk::Pipeline,
	composite: vk::Pipeline,
}

/// Size of bloom level `level` for a full-size image (matches `post_layout.glsl`).
fn level_size(width: u32, height: u32, level: u32) -> (u32, u32) {
	((width >> (level + 1)).max(1), (height >> (level + 1)).max(1))
}

fn groups(size: (u32, u32)) -> [u32; 3] {
	[size.0.div_ceil(8), size.1.div_ceil(8), 1]
}

impl PostPipelines {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			luminance: make("post_luminance.comp"),
			downsample: make("bloom_downsample.comp"),
			blur: make("bloom_blur.comp"),
			upsample: make("bloom_upsample.comp"),
			composite: make("post_composite.comp"),
		}
	}

	/// Records the whole chain. Input: `uSceneColor`; output: `iPostA` (sRGB encoded).
	pub fn record(
		&self,
		dispatcher: &Dispatcher,
		variant: usize,
		width: u32,
		height: u32,
		settings: &PostSettings,
	) {
		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.compute_default(self.luminance, variant, &none, [1, 1, 1]);
		dispatcher.gpu_mark("luminance");

		let downsample = push([0.8, 0.6, 0.0, 0.0], [0.0; 4]);
		dispatcher.compute_default(self.downsample, variant, &downsample, groups(level_size(width, height, 0)));
		for level in 1..BLOOM_LEVELS {
			let constants = push([level as f32, 0.0, 0.0, 0.0], [0.0; 4]);
			dispatcher.compute_default(self.blur, variant, &constants, groups(level_size(width, height, level)));
		}
		for level in (0..BLOOM_LEVELS - 1).rev() {
			let constants = push([level as f32, 0.0, 0.0, 0.0], [0.0; 4]);
			dispatcher.compute_default(self.upsample, variant, &constants, groups(level_size(width, height, level)));
		}
		dispatcher.gpu_mark("bloom");

		let composite = push(
			[settings.bloom_intensity, settings.tonemapper, settings.vignette, 0.0],
			[settings.hud_dim as u32 as f32, settings.show_hud as u32 as f32, 0.0, 0.0],
		);
		dispatcher.compute_default(self.composite, variant, &composite, groups((width, height)));
		dispatcher.gpu_mark("tonemap_composite");
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in [self.luminance, self.downsample, self.blur, self.upsample, self.composite] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
