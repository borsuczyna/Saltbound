//! Read back of the plants that fell apart (binding 206, `shaders/flora/flora_broken.glsl`): the count
//! is cleared before the ground pass, the list copied into a host buffer of the frame's slot after
//! it, and parsed once the slot's fence has signalled (`world::flora::broken`).

use ash::vk;

use crate::renderer::frame_sync::FRAMES_IN_FLIGHT;
use crate::vulkan::{Buffer, VulkanContext};
use crate::world::flora::broken::{BrokenPlant, BROKEN_BYTES};

struct Slot {
	host: Buffer,
	asked: bool,
}

pub struct BrokenReadback {
	slots: Vec<Slot>,
}

impl BrokenReadback {
	pub fn new(context: &VulkanContext) -> Self {
		let slots = (0..FRAMES_IN_FLIGHT)
			.map(|_| Slot { host: Buffer::readback(context, BROKEN_BYTES, vk::BufferUsageFlags::TRANSFER_DST), asked: false })
			.collect();
		Self { slots }
	}

	/// Nothing fell apart yet this frame; before the ground pass.
	pub fn record_clear(&self, context: &VulkanContext, command_buffer: vk::CommandBuffer, list: &Buffer) {
		unsafe { context.device.cmd_fill_buffer(command_buffer, list.buffer, 0, 16, 0) };
	}

	/// After the ground pass: the list into the host buffer of `slot`.
	pub fn record_copy(&mut self, context: &VulkanContext, command_buffer: vk::CommandBuffer, list: &Buffer, slot: usize) {
		let target = &mut self.slots[slot];
		let region = vk::BufferCopy::default().size(BROKEN_BYTES);
		unsafe { context.device.cmd_copy_buffer(command_buffer, list.buffer, target.host.buffer, &[region]) };
		target.asked = true;
	}

	/// The plants of the frame that last used `slot`. Call after its fence signalled.
	pub fn collect(&mut self, slot: usize) -> Vec<BrokenPlant> {
		let source = &mut self.slots[slot];
		if !std::mem::take(&mut source.asked) {
			return Vec::new();
		}
		BrokenPlant::list_from_gpu(source.host.read_slice::<f32>((BROKEN_BYTES / 4) as usize))
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for slot in &self.slots {
			slot.host.destroy(context);
		}
	}
}
