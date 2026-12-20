//! Atmosphere look-up tables (Hillaire 2020) and their per-frame update passes.

use ash::vk;

use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::image::ImageDesc;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Buffer, Image, VulkanContext};

pub struct AtmosphereResources {
	pub transmittance: Image,
	pub multi_scatter: Image,
	pub sky_view: Image,
	pub aerial: Image,
	pub sky_sh: Buffer,
	transmittance_pipeline: vk::Pipeline,
	multi_scatter_pipeline: vk::Pipeline,
	sky_view_pipeline: vk::Pipeline,
	aerial_pipeline: vk::Pipeline,
	sh_pipeline: vk::Pipeline,
}

impl AtmosphereResources {
	pub fn new(
		context: &VulkanContext,
		pool: vk::CommandPool,
		descriptors: &GlobalDescriptors,
	) -> Self {
		let usage = vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED;
		let format = vk::Format::R16G16B16A16_SFLOAT;
		let transmittance = Image::new(context, &ImageDesc::new_2d(256, 64, format, usage));
		let multi_scatter = Image::new(context, &ImageDesc::new_2d(32, 32, format, usage));
		let sky_view = Image::new(context, &ImageDesc::new_2d(192, 108, format, usage));
		let aerial = Image::new(context, &ImageDesc::new_3d(32, format, usage));
		let sky_sh = Buffer::device_local(context, 9 * 16, vk::BufferUsageFlags::STORAGE_BUFFER);
		submit_once(context, pool, |command_buffer| {
			for image in [&transmittance, &multi_scatter, &sky_view, &aerial] {
				transition_image(
					context,
					command_buffer,
					image,
					vk::ImageLayout::UNDEFINED,
					vk::ImageLayout::GENERAL,
				);
			}
		});
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			transmittance,
			multi_scatter,
			sky_view,
			aerial,
			sky_sh,
			transmittance_pipeline: make("atmo_transmittance.comp"),
			multi_scatter_pipeline: make("atmo_multiscatter.comp"),
			sky_view_pipeline: make("atmo_skyview.comp"),
			aerial_pipeline: make("atmo_aerial.comp"),
			sh_pipeline: make("atmo_sh.comp"),
		}
	}

	/// Static LUTs; they only depend on the atmosphere parameters.
	pub fn record_bake(&self, dispatcher: &Dispatcher, variant: usize) {
		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.compute_default(self.transmittance_pipeline, variant, &none, [32, 8, 1]);
		dispatcher.compute_default(self.multi_scatter_pipeline, variant, &none, [32, 32, 1]);
	}

	/// Camera / sun dependent LUTs, once per frame.
	pub fn record_frame(&self, dispatcher: &Dispatcher, variant: usize) {
		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.compute_default(self.sky_view_pipeline, variant, &none, [24, 14, 1]);
		dispatcher.gpu_mark("sky_view");
		dispatcher.compute_default(self.aerial_pipeline, variant, &none, [8, 8, 8]);
		dispatcher.gpu_mark("aerial_perspective");
		dispatcher.compute_default(self.sh_pipeline, variant, &none, [1, 1, 1]);
		dispatcher.gpu_mark("sky_sh");
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in [&self.transmittance, &self.multi_scatter, &self.sky_view, &self.aerial] {
			image.destroy(context);
		}
		self.sky_sh.destroy(context);
		for pipeline in [
			self.transmittance_pipeline,
			self.multi_scatter_pipeline,
			self.sky_view_pipeline,
			self.aerial_pipeline,
			self.sh_pipeline,
		] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
