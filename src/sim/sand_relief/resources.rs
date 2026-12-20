//! GPU state of the fine relief (bindings 95, 160-165): the relief texture with its mips, its
//! tiles, the fresh values of a step, the bank of tiles that left the window, the transit grid of
//! the main grid, and the height changes the main grid took over for it.

use ash::vk;

use super::window::{MAX_JOBS, PAGES, SIDE};
use crate::sim::images::mip_view;
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Buffer, Image, VulkanContext};

/// Levels of the relief texture (swash MIPS).
pub const MIPS: u32 = 4;
/// Tiles the bank holds, 2 kB each (SAND_RELIEF_BANK).
pub const BANK: u64 = 8192;
/// Most tiles per side of the window (SAND_RELIEF_MAX_TILES = 128^2).
const MAX_TILES: u64 = 16384;
/// Byte offset of the indirect arguments in the tile buffer, after the moves.
pub const ARGS_OFFSET: u64 = MAX_JOBS as u64 * 16;
/// Bytes of the tile buffer: moves, arguments, state, marks, jobs (SandReliefTiles).
const TILE_BYTES: u64 = ARGS_OFFSET + 16 + 2 * MAX_TILES * 4 + MAX_JOBS as u64 * 4;
/// Bytes of the bank: head, owners, pages, tiles (SandReliefBank).
const BANK_BYTES: u64 = 16 + BANK * 8 + (PAGES * PAGES) as u64 * 4 + BANK * 512 * 4;

/// Halves of the transit buffer: sand read and written by alternate steps, then the soil in each
/// (`sandExcessSoil` in shaders/sim/sand_grid/sand_grid_common.glsl).
pub const TRANSIT_HALVES: u64 = 4;
/// Offset of the soil halves behind the sand halves, in halves.
pub const TRANSIT_SOIL_HALVES: u64 = 2;

/// Cells per side of the transit grid of a main grid of `cells` (swash transitSide): a quarter of the
/// domain around the visitor, a power of two.
pub fn transit_side(cells: u32) -> u32 {
	1 << (cells / 4).ilog2()
}

pub struct ReliefResources {
	/// Metres to add to the spline surface of the main grid (r32f, MIPS levels, toroidal).
	pub relief: Image,
	/// Storage views of mips 1.. (mip 0 is `relief.view`).
	pub relief_mips: Vec<vk::ImageView>,
	/// Height changes the main grid took over for the fine relief (r32i, texel slots).
	pub fine_change: Image,
	/// Height changes of the main grid by grains and held sand (r32i, sand cells).
	pub cell_change: Image,
	/// The changes of `cell_change` laid by grains, weighted by their soil share (r32i, sand cells).
	pub cell_soil: Image,
	pub tiles: Buffer,
	pub fresh: Buffer,
	pub bank: Buffer,
	/// Sand in transit (two halves), then the soil in it (two halves of the same layout).
	pub transit: Buffer,
	/// Bytes of one half of the transit grid.
	pub transit_half: u64,
}

impl ReliefResources {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, texels: u32, sand_cells: u32) -> Self {
		let usage = vk::ImageUsageFlags::STORAGE
			| vk::ImageUsageFlags::SAMPLED
			| vk::ImageUsageFlags::TRANSFER_SRC
			| vk::ImageUsageFlags::TRANSFER_DST;
		let relief = Image::new(context, &ImageDesc::new_2d(texels, texels, vk::Format::R32_SFLOAT, usage).with_mips(MIPS));
		let relief_mips = (1..MIPS).map(|mip| mip_view(context, &relief, mip)).collect();
		let square = |side: u32| Image::new(context, &ImageDesc::new_2d(side, side, vk::Format::R32_SINT, usage));
		let buffer = |size: u64| {
			Buffer::device_local(
				context,
				size,
				vk::BufferUsageFlags::STORAGE_BUFFER
					| vk::BufferUsageFlags::INDIRECT_BUFFER
					| vk::BufferUsageFlags::TRANSFER_DST,
			)
		};
		let side = transit_side(sand_cells) as u64;
		let transit_half = side * side * 4;
		let resources = Self {
			relief,
			relief_mips,
			fine_change: square(texels),
			cell_change: square(sand_cells),
			cell_soil: square(sand_cells),
			tiles: buffer(TILE_BYTES),
			fresh: buffer(MAX_JOBS as u64 * (SIDE * SIDE) as u64 * 4),
			bank: buffer(BANK_BYTES),
			transit: buffer(TRANSIT_HALVES * transit_half),
			transit_half,
		};
		resources.initialise(context, pool);
		resources
	}

	/// Flat relief, empty bank, nothing in transit.
	pub fn initialise(&self, context: &VulkanContext, pool: vk::CommandPool) {
		submit_once(context, pool, |command_buffer| unsafe {
			let device = &context.device;
			let zero = vk::ClearColorValue { uint32: [0; 4] };
			for image in [&self.relief, &self.fine_change, &self.cell_change, &self.cell_soil] {
				transition_image(context, command_buffer, image, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
				device.cmd_clear_color_image(command_buffer, image.image, vk::ImageLayout::GENERAL, &zero, &[image.subresource_range()]);
			}
			for buffer in [&self.tiles, &self.fresh, &self.bank, &self.transit] {
				device.cmd_fill_buffer(command_buffer, buffer.buffer, 0, vk::WHOLE_SIZE, 0);
			}
		});
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for &view in &self.relief_mips {
			unsafe { context.device.destroy_image_view(view, None) };
		}
		for image in [&self.relief, &self.fine_change, &self.cell_change, &self.cell_soil] {
			image.destroy(context);
		}
		for buffer in [&self.tiles, &self.fresh, &self.bank, &self.transit] {
			buffer.destroy(context);
		}
	}
}
