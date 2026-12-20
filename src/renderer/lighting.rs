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
	cache_pipeline: vk::Pipeline,
}

impl LightingResources {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, descriptors: &GlobalDescriptors) -> Self {
		let usage = vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED;
		let format = vk::Format::R16G16B16A16_SFLOAT;
		let cache = Image::new(context, &ImageDesc::new_2d(LIGHT_CACHE_SIZE, LIGHT_CACHE_SIZE, format, usage));
		submit_once(context, pool, |command_buffer| {
			transition_image(context, command_buffer, &cache, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
		});
		let cache_pipeline = create_compute_pipeline(context, descriptors.pipeline_layout, "lighting_cache.comp");
		Self { cache, cache_pipeline }
	}

	/// Refreshes the cache from the current terrain, sun and sky. Run after the simulation step.
	pub fn record_frame(&self, dispatcher: &Dispatcher, variant: usize) {
		let none = push([0.0; 4], [0.0; 4]);
		let groups = LIGHT_CACHE_SIZE / WORKGROUP_SIZE;
		dispatcher.compute_default(self.cache_pipeline, variant, &none, [groups, groups, 1]);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.cache.destroy(context);
		unsafe { context.device.destroy_pipeline(self.cache_pipeline, None) };
	}
}
