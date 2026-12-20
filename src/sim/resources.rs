//! GPU images and buffers holding the simulation state.

use ash::vk;

use super::images::{GridSizes, SimImages};
use super::params::create_params_buffer;
use super::sand::SandResources;
use crate::vulkan::commands::submit_once;
use crate::vulkan::image::ImageDesc;
use crate::vulkan::upload::fill_image;
use crate::vulkan::{Buffer, Image, VulkanContext};

/// Number of uint counters in the shared counter buffer.
pub const COUNTER_COUNT: usize = 16;

pub struct SimResources {
	pub resolution: u32,
	pub beach: super::beach::Beach,
	pub terrain: [Image; 2],
	/// Focusing of the sunlight on the bed, water grid.
	pub caustics: Image,
	pub counters: Buffer,
	pub sand: SandResources,
	/// Images of the simulation core (bindings 151-158).
	pub images: SimImages,
	/// Parameters of the simulation core (binding 150), rewritten every frame.
	pub params: Buffer,
}

fn storage_sampled_usage() -> vk::ImageUsageFlags {
	vk::ImageUsageFlags::STORAGE
		| vk::ImageUsageFlags::SAMPLED
		| vk::ImageUsageFlags::TRANSFER_SRC
		| vk::ImageUsageFlags::TRANSFER_DST
}

impl SimResources {
	/// Creates all state images and uploads the initial terrain (`terrain_texels`: r,g,b,a per cell).
	pub fn new(
		context: &VulkanContext,
		pool: vk::CommandPool,
		sizes: GridSizes,
		terrain_texels: &[[f32; 4]],
	) -> Self {
		let resolution = sizes.sand;
		let usage = storage_sampled_usage();
		let make = |side, format| Image::new(context, &ImageDesc::new_2d(side, side, format, usage));
		let rgba = vk::Format::R32G32B32A32_SFLOAT;
		let resources = Self {
			resolution,
			beach: super::beach::Beach::new(context, pool, resolution),
			sand: SandResources::new(context, pool, resolution),
			terrain: [make(resolution, rgba), make(resolution, rgba)],
			caustics: make(sizes.water, vk::Format::R16_SFLOAT),
			images: SimImages::new(context, pool, sizes),
			params: create_params_buffer(context),
			counters: Buffer::device_local(
				context,
				(COUNTER_COUNT * 4) as u64,
				vk::BufferUsageFlags::STORAGE_BUFFER
					| vk::BufferUsageFlags::TRANSFER_SRC
					| vk::BufferUsageFlags::TRANSFER_DST,
			),
		};
		resources.initialise(context, pool, terrain_texels);
		resources
	}

	/// Re-initialises every image (used when the island is regenerated).
	pub fn reset(&self, context: &VulkanContext, pool: vk::CommandPool, terrain: &[[f32; 4]]) {
		self.initialise(context, pool, terrain);
		self.sand.initialise(context, pool);
	}

	fn initialise(&self, context: &VulkanContext, pool: vk::CommandPool, terrain: &[[f32; 4]]) {
		let all_images: Vec<&Image> = [
			&self.beach.rest,
			&self.terrain[0],
			&self.terrain[1],
			&self.caustics,
		]
		.to_vec();
		submit_once(context, pool, |command_buffer| {
			for image in &all_images {
				crate::vulkan::commands::transition_image(
					context,
					command_buffer,
					image,
					vk::ImageLayout::UNDEFINED,
					vk::ImageLayout::GENERAL,
				);
			}
			unsafe {
				let zero = vk::ClearColorValue { float32: [0.0; 4] };
				for image in &all_images {
					context.device.cmd_clear_color_image(
						command_buffer,
						image.image,
						vk::ImageLayout::GENERAL,
						&zero,
						&[image.subresource_range()],
					);
				}
				context.device.cmd_fill_buffer(command_buffer, self.counters.buffer, 0, vk::WHOLE_SIZE, 0);
				context.device.cmd_fill_buffer(command_buffer, self.params.buffer, 0, vk::WHOLE_SIZE, 0);
			}
		});

		// Immutable datum for burying pebbles. Refresh only when the island is rebuilt.
		let rest: Vec<f32> = terrain.iter().map(|t| t[0]).collect();
		fill_image(context, pool, &self.beach.rest, bytemuck::cast_slice(&rest));
		let terrain_bytes: &[u8] = bytemuck::cast_slice(terrain);
		fill_image(context, pool, &self.terrain[0], terrain_bytes);
		fill_image(context, pool, &self.terrain[1], terrain_bytes);
		// The water starts still at the sea level on the first step (reset in water_prepare.comp).
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in &self.terrain {
			image.destroy(context);
		}
		self.caustics.destroy(context);
		self.images.destroy(context);
		self.params.destroy(context);
		self.counters.destroy(context);
		self.sand.destroy(context);
		self.beach.destroy(context);
	}
}
