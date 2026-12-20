//! World-space terrain irradiance cache: a coarse grid over the sim domain holding the
//! outgoing radiance of the terrain (used for bounce light) and wide-range sky visibility.

use ash::vk;

use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::image::ImageDesc;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Image, VulkanContext};

/// Cache resolution in cells per side (must match LIGHT_CACHE_SIZE in lighting_cache.comp).
pub const LIGHT_CACHE_SIZE: u32 = 256;
const WORKGROUP_SIZE: u32 = 8;

pub struct LightingResources {
	pub cache: Image,
	last_key: Option<(glam::Vec3, Option<glam::Vec3>, bool)>,
	cache_pipeline: vk::Pipeline,
}

impl LightingResources {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, descriptors: &GlobalDescriptors) -> Self {
		let usage = vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED;
		let format = vk::Format::R16G16B16A16_SFLOAT;
		let cache = Image::new(context, &ImageDesc::new_2d(2 * LIGHT_CACHE_SIZE, 2 * LIGHT_CACHE_SIZE, format, usage));
		submit_once(context, pool, |command_buffer| {
			transition_image(context, command_buffer, &cache, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
		});
		let cache_pipeline = create_compute_pipeline(context, descriptors.pipeline_layout, "lighting_cache.comp");
		Self { cache, cache_pipeline, last_key: None }
	}

	/// Camera, frame index and exposure do not affect world-space irradiance.
	/// GPU tile classification handles erosion, digging and moisture after simulation.
	pub fn record_frame(&mut self, dispatcher: &Dispatcher, variant: usize, input: &super::FrameInput) {
		let key = (input.sun_direction, input.rock, input.path_trace);
		let reset = self.last_key != Some(key);
		self.last_key = Some(key);
		let groups = LIGHT_CACHE_SIZE / WORKGROUP_SIZE;
		// Each compute_default ends in a memory barrier. The three stages use
		// disjoint regions of one atlas and never sample a neighbour being written.
		let passes = if input.path_trace { 3 } else { 1 };
		for stage in 0..passes {
			let constants = push([stage as f32, reset as u32 as f32, 0.0, 0.0], [0.0; 4]);
			dispatcher.compute_default(self.cache_pipeline, variant, &constants, [groups, groups, 1]);
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.cache.destroy(context);
		unsafe { context.device.destroy_pipeline(self.cache_pipeline, None) };
	}
}
