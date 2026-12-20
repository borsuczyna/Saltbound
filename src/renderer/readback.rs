//! Asynchronous GPU -> CPU readback (never blocks: consumed after the frame's fence).

use ash::vk;

use crate::sim::resources::COUNTER_COUNT;
use crate::vulkan::{Buffer, VulkanContext};

/// Edge length (cells) of the terrain window read back around the player.
pub const WINDOW_SIZE: usize = 96;

/// Host-visible destination buffers for one frame in flight.
pub struct ReadbackSlot {
	pub counters: Buffer,
	pub terrain_window: Buffer,
	pub water_window: Buffer,
	/// Window origin (cells) recorded when the copy was issued.
	pub window_origin: (usize, usize),
	pub valid: bool,
}

impl ReadbackSlot {
	pub fn new(context: &VulkanContext) -> Self {
		let window_bytes = (WINDOW_SIZE * WINDOW_SIZE * 16) as u64;
		let usage = vk::BufferUsageFlags::TRANSFER_DST;
		Self {
			counters: Buffer::readback(context, (COUNTER_COUNT * 4) as u64, usage),
			terrain_window: Buffer::readback(context, window_bytes, usage),
			water_window: Buffer::readback(context, window_bytes, usage),
			window_origin: (0, 0),
			valid: false,
		}
	}

	pub fn counters(&self) -> &[u32] {
		self.counters.read_slice::<u32>(COUNTER_COUNT)
	}

	pub fn terrain(&self) -> &[[f32; 4]] {
		self.terrain_window.read_slice::<[f32; 4]>(WINDOW_SIZE * WINDOW_SIZE)
	}

	pub fn water(&self) -> &[[f32; 4]] {
		self.water_window.read_slice::<[f32; 4]>(WINDOW_SIZE * WINDOW_SIZE)
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.counters.destroy(context);
		self.terrain_window.destroy(context);
		self.water_window.destroy(context);
	}
}

fn window_region(offset: (usize, usize)) -> vk::BufferImageCopy {
	vk::BufferImageCopy::default()
		.image_subresource(vk::ImageSubresourceLayers {
			aspect_mask: vk::ImageAspectFlags::COLOR,
			mip_level: 0,
			base_array_layer: 0,
			layer_count: 1,
		})
		.image_offset(vk::Offset3D { x: offset.0 as i32, y: offset.1 as i32, z: 0 })
		.image_extent(vk::Extent3D { width: WINDOW_SIZE as u32, height: WINDOW_SIZE as u32, depth: 1 })
}

/// Records copies of the counter buffer and the player window into `slot`: the sand and the water
/// of the windows the simulation packed around `origin` of the sand grid (`Simulation::record_window`).
pub fn record_copies(
	context: &VulkanContext,
	command_buffer: vk::CommandBuffer,
	slot: &mut ReadbackSlot,
	counters: &Buffer,
	sand_window: &crate::vulkan::Image,
	water_window: &crate::vulkan::Image,
	origin: (usize, usize),
) {
	unsafe {
		let counter_region = vk::BufferCopy::default().size((COUNTER_COUNT * 4) as u64);
		context.device.cmd_copy_buffer(command_buffer, counters.buffer, slot.counters.buffer, &[counter_region]);
		context.device.cmd_copy_image_to_buffer(
			command_buffer,
			sand_window.image,
			vk::ImageLayout::GENERAL,
			slot.terrain_window.buffer,
			&[window_region((0, 0))],
		);
		context.device.cmd_copy_image_to_buffer(
			command_buffer,
			water_window.image,
			vk::ImageLayout::GENERAL,
			slot.water_window.buffer,
			&[window_region((0, 0))],
		);
	}
	slot.window_origin = origin;
	slot.valid = true;
}
