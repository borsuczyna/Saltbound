//! GPU images and buffers holding the simulation state.

use ash::vk;

use super::images::{slot, GridSizes, SimImages, ORIGIN_CELLS, ROOT_CELLS};
use super::params::create_params_buffer;
use super::sand::SandResources;
use super::sand_grid::{origin::origin_texels, TILE_BUFFER_BYTES};
use super::sand_relief::{self, resources::ReliefResources};
use super::water::SEA_LEVEL;
use crate::vulkan::commands::submit_once;
use crate::vulkan::image::ImageDesc;
use crate::vulkan::upload::fill_image;
use crate::vulkan::{Buffer, Image, VulkanContext};

/// Number of uint counters in the shared counter buffer.
pub const COUNTER_COUNT: usize = 16;

pub struct SimResources {
	pub resolution: u32,
	pub domain: f32,
	pub beach: super::beach::Beach,
	/// Focusing of the sunlight on the bed, water grid.
	pub caustics: Image,
	pub counters: Buffer,
	pub sand: SandResources,
	/// The fine relief around the visitor and the transit grid of the main grid (95, 96, 160-165).
	pub relief: ReliefResources,
	/// Images of the simulation core (bindings 151-158).
	pub images: SimImages,
	/// Parameters of the simulation core (binding 150), rewritten every frame.
	pub params: Buffer,
	/// Tiles of the main sand grid (binding 159): which are awake, and what the tools meet.
	pub sand_tiles: Buffer,
}

fn storage_sampled_usage() -> vk::ImageUsageFlags {
	vk::ImageUsageFlags::STORAGE
		| vk::ImageUsageFlags::SAMPLED
		| vk::ImageUsageFlags::TRANSFER_SRC
		| vk::ImageUsageFlags::TRANSFER_DST
}

impl SimResources {
	/// Creates all state images and uploads the initial terrain (`terrain_texels`: r = sand height,
	/// one texel per sand cell over a domain of `domain` metres).
	pub fn new(
		context: &VulkanContext,
		pool: vk::CommandPool,
		sizes: GridSizes,
		domain: f32,
		terrain_texels: &[[f32; 4]],
	) -> Self {
		let resolution = sizes.sand;
		let usage = storage_sampled_usage();
		let make = |side, format| Image::new(context, &ImageDesc::new_2d(side, side, format, usage));
		let resources = Self {
			resolution,
			domain,
			beach: super::beach::Beach::new(context, pool, resolution),
			sand: SandResources::new(context, pool, resolution),
			caustics: make(sizes.water, vk::Format::R16_SFLOAT),
			relief: ReliefResources::new(context, pool, sand_relief::texels_for(resolution), resolution),
			images: SimImages::new(context, pool, sizes, sand_relief::texels_for(resolution) / 2),
			params: create_params_buffer(context),
			sand_tiles: Buffer::device_local(
				context,
				TILE_BUFFER_BYTES,
				vk::BufferUsageFlags::STORAGE_BUFFER
					| vk::BufferUsageFlags::INDIRECT_BUFFER
					| vk::BufferUsageFlags::TRANSFER_DST,
			),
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
		self.relief.initialise(context, pool);
	}

	fn initialise(&self, context: &VulkanContext, pool: vk::CommandPool, terrain: &[[f32; 4]]) {
		let all_images: Vec<&Image> = [&self.beach.rest, &self.caustics].to_vec();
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
				context.device.cmd_fill_buffer(command_buffer, self.sand_tiles.buffer, 0, vk::WHOLE_SIZE, 0);
			}
		});

		// Immutable datum for burying pebbles. Refresh only when the island is rebuilt.
		let rest: Vec<f32> = terrain.iter().map(|t| t[0]).collect();
		fill_image(context, pool, &self.beach.rest, bytemuck::cast_slice(&rest));
		// Both halves of the sand height pair start alike: tiles that never wake must agree. The
		// state and the ground water are built from them on the first step (sand_init.comp,
		// sand_ground_fill.comp).
		let heights: &[u8] = bytemuck::cast_slice(&rest);
		fill_image(context, pool, self.images.r32(slot::R32_SAND), heights);
		fill_image(context, pool, self.images.r32(slot::R32_SAND + 1), heights);
		let origin = origin_texels(terrain, self.resolution as usize, ORIGIN_CELLS as usize, self.domain, SEA_LEVEL);
		fill_image(context, pool, self.images.rg32(slot::RG32_ORIGIN), bytemuck::cast_slice(&origin));
		// The water starts still at the sea level on the first step (reset in water_prepare.comp).
	}

	/// Uploads the hold of the roots of a new planting (`R32_ROOTS`). The GPU must be idle.
	pub fn set_root_map(&self, context: &VulkanContext, pool: vk::CommandPool, roots: &super::sand_grid::roots::RootMap) {
		debug_assert_eq!(roots.cells, ROOT_CELLS as usize, "root map and its image differ in size");
		fill_image(context, pool, self.images.r32(slot::R32_ROOTS), bytemuck::cast_slice(&roots.hold));
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.caustics.destroy(context);
		self.images.destroy(context);
		self.params.destroy(context);
		self.sand_tiles.destroy(context);
		self.counters.destroy(context);
		self.sand.destroy(context);
		self.relief.destroy(context);
		self.beach.destroy(context);
	}
}
