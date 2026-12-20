//! GPU images and buffers holding the simulation state.

use ash::vk;

use super::sand::SandResources;
use super::climate::create_climate_buffer;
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
	pub water: Image,
	pub flux: Image,
	pub sediment: [Image; 2],
	pub foam: [Image; 2],
	pub caustics: Image,
	pub counters: Buffer,
	pub sand: SandResources,
	/// Wave climate for the open-ocean surface (binding 110), rewritten every frame.
	pub climate: Buffer,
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
		resolution: u32,
		terrain_texels: &[[f32; 4]],
	) -> Self {
		let usage = storage_sampled_usage();
		let make = |format| Image::new(context, &ImageDesc::new_2d(resolution, resolution, format, usage));
		let rgba = vk::Format::R32G32B32A32_SFLOAT;
		let single = vk::Format::R32_SFLOAT;
		let resources = Self {
			resolution,
			beach: super::beach::Beach::new(context, pool, resolution),
			sand: SandResources::new(context, pool, resolution),
			terrain: [make(rgba), make(rgba)],
			water: make(rgba),
			flux: make(rgba),
			sediment: [make(single), make(single)],
			foam: [make(vk::Format::R16G16B16A16_SFLOAT), make(vk::Format::R16G16B16A16_SFLOAT)],
			caustics: make(vk::Format::R16_SFLOAT),
			climate: create_climate_buffer(context),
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
			&self.water,
			&self.flux,
			&self.sediment[0],
			&self.sediment[1],
			&self.foam[0],
			&self.foam[1],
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
				context.device.cmd_fill_buffer(command_buffer, self.climate.buffer, 0, vk::WHOLE_SIZE, 0);
			}
		});

		// Immutable datum for burying pebbles. Refresh only when the island is rebuilt.
		let rest: Vec<f32> = terrain.iter().map(|t| t[0]).collect();
		fill_image(context, pool, &self.beach.rest, bytemuck::cast_slice(&rest));
		let terrain_bytes: &[u8] = bytemuck::cast_slice(terrain);
		fill_image(context, pool, &self.terrain[0], terrain_bytes);
		fill_image(context, pool, &self.terrain[1], terrain_bytes);

		// Still water filling every basin below sea level.
		let water: Vec<[f32; 4]> =
			terrain.iter().map(|texel| [(-texel[0]).max(0.0), 0.0, 0.0, 0.0]).collect();
		fill_image(context, pool, &self.water, bytemuck::cast_slice(&water));
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in self.terrain.iter().chain(&self.sediment).chain(&self.foam) {
			image.destroy(context);
		}
		self.water.destroy(context);
		self.flux.destroy(context);
		self.caustics.destroy(context);
		self.counters.destroy(context);
		self.sand.destroy(context);
		self.beach.destroy(context);
		self.climate.destroy(context);
	}
}
