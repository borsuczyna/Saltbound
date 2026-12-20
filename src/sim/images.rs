//! Images of the swash simulation core, bound as one descriptor array per texel format
//! (bindings 151-158, `shaders/common/sim_images.glsl`).
//!
//! Ping-pong pairs sit in two neighbouring slots of their array; one bit of the parity mask per
//! pair says which of the two holds the current state. Passes get the mask as push constant bits,
//! everything drawn after the simulation reads it from `G.simGrid.w`.

use ash::vk;

use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Image, VulkanContext};

/// Levels of the drawn water surface: the mesh far away reads coarser ones (swash SURFACE_MIPS).
pub const SURFACE_MIPS: u32 = 6;
/// Cells per side of the ground water grid (swash GROUND, scaled to the 160 m domain).
pub const GROUND_CELLS: u32 = 1024;
/// Cells per side of the undisturbed profile the beach returns to.
pub const ORIGIN_CELLS: u32 = 1024;
/// Texels per side of the readback window around the player.
pub const WINDOW_CELLS: u32 = 96;
/// Most texels per side of the body map (swash BodyMaps `wide`).
pub const BODY_CELLS: u32 = 2048;
/// Texels per side of the root hold map (16 cm), drawn on the CPU from the planting.
pub const ROOT_CELLS: u32 = 1024;

/// Slots of the four arrays, mirroring `sim_images.glsl` (some are only used by shaders).
#[allow(dead_code)]
pub mod slot {
	pub const RGBA32_WATER: usize = 0;
	pub const RGBA32_DRIFT: usize = 2;
	pub const RGBA32_GROUND: usize = 4;
	pub const RGBA32_WINDOW_SAND: usize = 6;
	pub const RGBA32_WINDOW_WATER: usize = 7;
	pub const RGBA32_COUNT: usize = 8;

	pub const R32_LOAD: usize = 0;
	pub const R32_DAMP: usize = 2;
	pub const R32_SAND: usize = 4;
	pub const R32_SEEPAGE: usize = 6;
	pub const R32_ROOTS: usize = 7;
	pub const R32_COUNT: usize = 8;

	pub const RG32_FREE: usize = 0;
	pub const RG32_BASE: usize = 1;
	pub const RG32_ORIGIN: usize = 2;
	pub const RG32_SURFACE: usize = 3;
	pub const RG32_HIDDEN: usize = 4;
	pub const RG32_SAMPLED: usize = 5;
	pub const RG32_STORAGE: usize = 10;

	pub const RGBA16_FOAM: usize = 0;
	pub const RGBA16_ZONE: usize = 2;
	pub const RGBA16_ROLLER: usize = 4;
	pub const RGBA16_SAND_STATE: usize = 6;
	pub const RGBA16_SLOPE: usize = 8;
	pub const RGBA16_FLOW: usize = 9;
	pub const RGBA16_FRONTS: usize = 10;
	pub const RGBA16_RAFT: usize = 11;
	pub const RGBA16_SOLIDS: usize = 12;
	pub const RGBA16_BODIES: usize = 13;
	pub const RGBA16_BODIES_FINE: usize = 14;
	pub const RGBA16_COUNT: usize = 15;
}

/// Bits of the parity mask, one per ping-pong pair (`PAIR_*` in `sim_images.glsl`).
#[allow(dead_code)]
pub mod pair {
	pub const WATER: u32 = 1 << 0;
	pub const DRIFT: u32 = 1 << 1;
	pub const GROUND: u32 = 1 << 2;
	pub const LOAD: u32 = 1 << 3;
	pub const DAMP: u32 = 1 << 4;
	pub const SAND: u32 = 1 << 5;
	pub const FOAM: u32 = 1 << 6;
	pub const ZONE: u32 = 1 << 7;
	pub const ROLLER: u32 = 1 << 8;
	pub const SAND_STATE: u32 = 1 << 9;
}

/// Sizes the simulation grids are built with.
#[derive(Clone, Copy)]
pub struct GridSizes {
	/// Water cells per side.
	pub water: u32,
	/// Sand cells per side of the main grid.
	pub sand: u32,
	/// Water cells per front block (swash FRONT_BLOCK): blocks of about 31 cm.
	pub front_block: u32,
	/// Water cells per foam raft block (swash RAFT_BLOCK): blocks of about 37 cm.
	pub raft_block: u32,
}

impl GridSizes {
	pub fn new(water: u32, sand: u32, domain: f32) -> Self {
		let dx = domain / water as f32;
		Self {
			water,
			sand,
			front_block: if dx < 0.12 { 4 } else { 2 },
			raft_block: ((0.375 / dx).round() as u32).max(2),
		}
	}

	pub fn front_blocks(&self) -> u32 {
		self.water.div_ceil(self.front_block)
	}

	pub fn raft_blocks(&self) -> u32 {
		self.water.div_ceil(self.raft_block)
	}
}

/// One image of an array plus the views that go into the descriptor slots.
struct Entry {
	image: Image,
	/// Storage views of mips 1.. (mip 0 is `image.view`).
	mip_views: Vec<vk::ImageView>,
}

pub struct SimImages {
	rgba32: Vec<Entry>,
	r32: Vec<Entry>,
	rg32: Vec<Entry>,
	rgba16: Vec<Entry>,
}

fn usage() -> vk::ImageUsageFlags {
	vk::ImageUsageFlags::STORAGE
		| vk::ImageUsageFlags::SAMPLED
		| vk::ImageUsageFlags::TRANSFER_SRC
		| vk::ImageUsageFlags::TRANSFER_DST
}

impl SimImages {
	/// `fine_bodies`: texels per side of the fine body map (half the fine relief).
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, sizes: GridSizes, fine_bodies: u32) -> Self {
		let make = |side: u32, format: vk::Format, mips: u32| {
			let image = Image::new(context, &ImageDesc::new_2d(side, side, format, usage()).with_mips(mips));
			let mip_views = (1..mips).map(|mip| mip_view(context, &image, mip)).collect();
			Entry { image, mip_views }
		};
		let water = sizes.water;
		let sand = sizes.sand;
		let blocks = sizes.front_blocks();

		let rgba32 = vk::Format::R32G32B32A32_SFLOAT;
		let r32 = vk::Format::R32_SFLOAT;
		let rg32 = vk::Format::R32G32_SFLOAT;
		let rgba16 = vk::Format::R16G16B16A16_SFLOAT;
		let images = Self {
			rgba32: vec![
				make(water, rgba32, 1),
				make(water, rgba32, 1),
				make(water, rgba32, 1),
				make(water, rgba32, 1),
				make(GROUND_CELLS, rgba32, 1),
				make(GROUND_CELLS, rgba32, 1),
				make(WINDOW_CELLS, rgba32, 1),
				make(WINDOW_CELLS, rgba32, 1),
			],
			r32: vec![
				make(water, r32, 1),
				make(water, r32, 1),
				make(water, r32, 1),
				make(water, r32, 1),
				make(sand, r32, 1),
				make(sand, r32, 1),
				make(water / 2, r32, 1),
				make(ROOT_CELLS, r32, 1),
			],
			rg32: vec![
				make(water, rg32, 1),
				make(water, rg32, 1),
				make(ORIGIN_CELLS, rg32, 1),
				make(water, rg32, SURFACE_MIPS),
				make(sand, rg32, 1),
			],
			rgba16: vec![
				make(water, rgba16, 1),
				make(water, rgba16, 1),
				make(blocks, rgba16, 1),
				make(blocks, rgba16, 1),
				make(blocks, rgba16, 1),
				make(blocks, rgba16, 1),
				make(sand, rgba16, 1),
				make(sand, rgba16, 1),
				make(water, rgba16, 1),
				make(water, rgba16, 1),
				make(blocks, rgba16, 1),
				make(sizes.raft_blocks(), rgba16, 1),
				make(water, rgba16, 1),
				make(sand.min(BODY_CELLS), rgba16, 1),
				make(fine_bodies, rgba16, 1),
			],
		};
		debug_assert_eq!(images.rgba32.len(), slot::RGBA32_COUNT);
		debug_assert_eq!(images.r32.len(), slot::R32_COUNT);
		debug_assert_eq!(images.rg32.len(), slot::RG32_SAMPLED);
		debug_assert_eq!(images.rgba16.len(), slot::RGBA16_COUNT);
		images.clear(context, pool);
		images
	}

	fn all(&self) -> impl Iterator<Item = &Image> {
		self.rgba32.iter().chain(&self.r32).chain(&self.rg32).chain(&self.rgba16).map(|entry| &entry.image)
	}

	/// Moves every image into GENERAL layout and clears it: still, dry, no foam, no solids.
	fn clear(&self, context: &VulkanContext, pool: vk::CommandPool) {
		submit_once(context, pool, |command_buffer| {
			for image in self.all() {
				transition_image(context, command_buffer, image, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
			}
			let zero = vk::ClearColorValue { float32: [0.0; 4] };
			for image in self.all() {
				unsafe {
					context.device.cmd_clear_color_image(
						command_buffer,
						image.image,
						vk::ImageLayout::GENERAL,
						&zero,
						&[image.subresource_range()],
					);
				}
			}
			// An empty solid map has inverted bounds (swash SolidMap clear value).
			let empty = vk::ClearColorValue { float32: [-1000.0, -1000.0, -1000.0, 1000.0] };
			let solids = &self.rgba16[slot::RGBA16_SOLIDS].image;
			// An empty body map: no underside and no fixed top anywhere (swash BodyMaps clear value).
			let no_bodies = vk::ClearColorValue { float32: [1000.0, 1000.0, 1000.0, 0.0] };
			let bodies = &self.rgba16[slot::RGBA16_BODIES].image;
			let fine = &self.rgba16[slot::RGBA16_BODIES_FINE].image;
			let no_fine_bodies = vk::ClearColorValue { float32: [1000.0, 1000.0, 0.0, 0.0] };
			unsafe {
				context.device.cmd_clear_color_image(
					command_buffer,
					solids.image,
					vk::ImageLayout::GENERAL,
					&empty,
					&[solids.subresource_range()],
				);
				context.device.cmd_clear_color_image(
					command_buffer,
					bodies.image,
					vk::ImageLayout::GENERAL,
					&no_bodies,
					&[bodies.subresource_range()],
				);
				context.device.cmd_clear_color_image(
					command_buffer,
					fine.image,
					vk::ImageLayout::GENERAL,
					&no_fine_bodies,
					&[fine.subresource_range()],
				);
			}
		});
	}

	pub fn rgba32(&self, index: usize) -> &Image {
		&self.rgba32[index].image
	}

	pub fn r32(&self, index: usize) -> &Image {
		&self.r32[index].image
	}

	pub fn rg32(&self, index: usize) -> &Image {
		&self.rg32[index].image
	}

	/// Sampled views of the four arrays (full mip chains), in slot order.
	pub fn sampled_views(&self) -> [Vec<vk::ImageView>; 4] {
		let views = |entries: &Vec<Entry>| entries.iter().map(|entry| entry.image.sampled_view).collect();
		[views(&self.rgba32), views(&self.r32), views(&self.rg32), views(&self.rgba16)]
	}

	/// Storage views of the four arrays in slot order; the surface has one slot per mip.
	pub fn storage_views(&self) -> [Vec<vk::ImageView>; 4] {
		let views = |entries: &Vec<Entry>| {
			entries
				.iter()
				.flat_map(|entry| std::iter::once(entry.image.view).chain(entry.mip_views.iter().copied()))
				.collect::<Vec<_>>()
		};
		let storage = [views(&self.rgba32), views(&self.r32), views(&self.rg32), views(&self.rgba16)];
		debug_assert_eq!(storage[2].len(), slot::RG32_STORAGE);
		storage
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for entry in self.rgba32.iter().chain(&self.r32).chain(&self.rg32).chain(&self.rgba16) {
			for &view in &entry.mip_views {
				unsafe { context.device.destroy_image_view(view, None) };
			}
			entry.image.destroy(context);
		}
	}
}

/// A storage view of one mip level.
pub fn mip_view(context: &VulkanContext, image: &Image, mip: u32) -> vk::ImageView {
	let info = vk::ImageViewCreateInfo::default()
		.image(image.image)
		.view_type(vk::ImageViewType::TYPE_2D)
		.format(image.format)
		.subresource_range(vk::ImageSubresourceRange {
			aspect_mask: vk::ImageAspectFlags::COLOR,
			base_mip_level: mip,
			level_count: 1,
			base_array_layer: 0,
			layer_count: 1,
		});
	unsafe { context.device.create_image_view(&info, None).unwrap() }
}
