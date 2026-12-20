//! Spectral FFT ocean: three 256x256 cascades evolved and transformed on the GPU.

use ash::vk;

use crate::config::OceanSettings;
use crate::ocean_spectrum::{generate_h0, N};
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::image::ImageDesc;
use crate::vulkan::mipmap::{full_mip_count, generate_mips};
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::upload::device_buffer_with_data;
use crate::vulkan::{Buffer, Image, VulkanContext};

const CASCADES: u32 = 3;

pub struct OceanResources {
	pub h0: Buffer,
	pub spectrum: Image,
	pub displacement: Image,
	pub normal: Image,
	pub settings: OceanSettings,
	evolve: vk::Pipeline,
	fft: vk::Pipeline,
	assemble: vk::Pipeline,
	foam: vk::Pipeline,
}

impl OceanResources {
	pub fn new(
		context: &VulkanContext,
		pool: vk::CommandPool,
		descriptors: &GlobalDescriptors,
		settings: OceanSettings,
		seed: u32,
	) -> Self {
		let h0_data = generate_h0(
			settings.cascade_lengths,
			settings.wind_speed,
			settings.wind_direction,
			settings.fetch,
			seed,
		);
		let h0 = device_buffer_with_data(
			context,
			pool,
			bytemuck::cast_slice(&h0_data),
			vk::BufferUsageFlags::STORAGE_BUFFER,
		);
		let size = N as u32;
		let spectrum = Image::new(
			context,
			&ImageDesc::new_2d_array(
				size,
				size,
				CASCADES,
				vk::Format::R32G32B32A32_SFLOAT,
				vk::ImageUsageFlags::STORAGE,
			),
		);
		// Mip chains (blit-generated every frame) give trilinear / anisotropic filtering of the far ocean.
		let usage = vk::ImageUsageFlags::STORAGE
			| vk::ImageUsageFlags::SAMPLED
			| vk::ImageUsageFlags::TRANSFER_SRC
			| vk::ImageUsageFlags::TRANSFER_DST;
		let make_half = || {
			Image::new(
				context,
				&ImageDesc::new_2d_array(size, size, CASCADES, vk::Format::R16G16B16A16_SFLOAT, usage)
					.with_mips(full_mip_count(size, size)),
			)
		};
		let displacement = make_half();
		let normal = make_half();
		submit_once(context, pool, |command_buffer| unsafe {
			let zero = vk::ClearColorValue { float32: [0.0; 4] };
			for image in [&spectrum, &displacement, &normal] {
				transition_image(
					context,
					command_buffer,
					image,
					vk::ImageLayout::UNDEFINED,
					vk::ImageLayout::GENERAL,
				);
			}
			for image in [&displacement, &normal] {
				context.device.cmd_clear_color_image(
					command_buffer,
					image.image,
					vk::ImageLayout::GENERAL,
					&zero,
					&[image.subresource_range()],
				);
			}
		});
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			h0,
			spectrum,
			displacement,
			normal,
			settings,
			evolve: make("ocean_evolve.comp"),
			fft: make("ocean_fft.comp"),
			assemble: make("ocean_assemble.comp"),
			foam: make("ocean_foam.comp"),
		}
	}

	pub fn record(&self, dispatcher: &Dispatcher, variant: usize, frame_dt: f32) {
		let settings = &self.settings;
		let tiles = (N as u32) / 8;
		dispatcher.compute_default(self.evolve, variant, &push([0.0; 4], [0.0; 4]), [tiles, tiles, CASCADES]);
		dispatcher.gpu_mark("evolve");
		for direction in [0.0, 1.0] {
			dispatcher.compute_default(
				self.fft,
				variant,
				&push([direction, 0.0, 0.0, 0.0], [0.0; 4]),
				[N as u32, 1, CASCADES],
			);
		}
		dispatcher.gpu_mark("fft");
		dispatcher.compute_default(
			self.assemble,
			variant,
			&push([settings.choppiness, 0.0, 0.0, 0.0], [0.0; 4]),
			[tiles, tiles, CASCADES],
		);
		dispatcher.gpu_mark("assemble");
		dispatcher.compute_default(
			self.foam,
			variant,
			&push(
				[0.0, settings.foam_gain, settings.foam_decay, settings.foam_bias],
				[frame_dt, 0.0, 0.0, 0.0],
			),
			[tiles, tiles, CASCADES],
		);
		dispatcher.gpu_mark("foam");
		// Displacement (xyz) and slope / foam / slope-energy (xyzw) mip chains for filtered sampling.
		generate_mips(dispatcher.context, dispatcher.command_buffer, &self.displacement);
		generate_mips(dispatcher.context, dispatcher.command_buffer, &self.normal);
		dispatcher.gpu_mark("mips");
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.h0.destroy(context);
		self.spectrum.destroy(context);
		self.displacement.destroy(context);
		self.normal.destroy(context);
		for pipeline in [self.evolve, self.fft, self.assemble, self.foam] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
