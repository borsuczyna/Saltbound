//! GPU resources of the detail editing passes: the per-tile activity countdown (binding 102) and
//! the work buffer with the indirect dispatch over active tiles, the tile list and the stamp
//! scratch sums (binding 103). Layouts mirror `shaders/common/sand_detail_editing.glsl`.

use ash::vk;

use crate::vulkan::commands::transition_image;
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Buffer, Image, VulkanContext};

/// Detail texels per activity tile side (ACTIVITY_TILE).
pub const ACTIVITY_TILE: u32 = 16;
/// Stamp scratch slots per frame (STAMP_SLOT_COUNT) and words per slot (STAMP_SLOT_WORDS).
pub const STAMP_SLOT_COUNT: usize = 16;
const STAMP_SLOT_WORDS: u64 = 4;
/// Slot words plus the two inventory totals (SCRATCH_WORDS).
const SCRATCH_WORDS: u64 = STAMP_SLOT_COUNT as u64 * STAMP_SLOT_WORDS + 2;
/// Indirect dispatch arguments plus one reserved word.
const HEADER_BYTES: u64 = 16;
pub const SCRATCH_OFFSET: u64 = HEADER_BYTES;
pub const SCRATCH_BYTES: u64 = SCRATCH_WORDS * 4;
const TILES_OFFSET: u64 = SCRATCH_OFFSET + SCRATCH_BYTES;

pub struct DetailEditingResources {
	pub activity: Image,
	pub work: Buffer,
}

impl DetailEditingResources {
	pub fn new(context: &VulkanContext, detail_resolution: u32) -> Self {
		let tiles_per_side = detail_resolution / ACTIVITY_TILE;
		// The window origin is aligned to 8 texels only, so one extra tile row / column is scanned.
		let tile_capacity = u64::from((tiles_per_side + 1) * (tiles_per_side + 1));
		let activity = Image::new(
			context,
			// Left half: relaxation countdown per tile, right half: "edited" flag per tile.
			&ImageDesc::new_2d(
				2 * tiles_per_side,
				tiles_per_side,
				vk::Format::R32_UINT,
				vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_DST,
			),
		);
		let work = Buffer::device_local(
			context,
			TILES_OFFSET + tile_capacity * 4,
			vk::BufferUsageFlags::STORAGE_BUFFER
				| vk::BufferUsageFlags::INDIRECT_BUFFER
				| vk::BufferUsageFlags::TRANSFER_DST,
		);
		Self { activity, work }
	}

	/// Clears the activity and the work buffer; the indirect group counts y and z are set to 1.
	pub fn record_initialise(&self, context: &VulkanContext, command_buffer: vk::CommandBuffer) {
		let device = &context.device;
		transition_image(context, command_buffer, &self.activity, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
		unsafe {
			device.cmd_clear_color_image(
				command_buffer,
				self.activity.image,
				vk::ImageLayout::GENERAL,
				&vk::ClearColorValue { uint32: [0; 4] },
				&[self.activity.subresource_range()],
			);
			device.cmd_fill_buffer(command_buffer, self.work.buffer, 0, vk::WHOLE_SIZE, 0);
			device.cmd_fill_buffer(command_buffer, self.work.buffer, 4, 8, 1);
		}
	}

	/// Per frame: empties the tile list (group count x) and the stamp scratch sums.
	pub fn record_frame_reset(&self, context: &VulkanContext, command_buffer: vk::CommandBuffer) {
		unsafe {
			context.device.cmd_fill_buffer(command_buffer, self.work.buffer, 0, 4, 0);
			context.device.cmd_fill_buffer(command_buffer, self.work.buffer, SCRATCH_OFFSET, SCRATCH_BYTES, 0);
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.activity.destroy(context);
		self.work.destroy(context);
	}
}
