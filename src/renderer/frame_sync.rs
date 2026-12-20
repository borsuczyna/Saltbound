//! Per-frame-in-flight command buffers and synchronisation objects.

use ash::vk;

use crate::vulkan::VulkanContext;

pub const FRAMES_IN_FLIGHT: usize = 2;

pub struct FrameSync {
	pub command_buffer: vk::CommandBuffer,
	pub image_available: vk::Semaphore,
	pub in_flight: vk::Fence,
}

impl FrameSync {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool) -> Self {
		unsafe {
			let allocate_info = vk::CommandBufferAllocateInfo::default()
				.command_pool(pool)
				.level(vk::CommandBufferLevel::PRIMARY)
				.command_buffer_count(1);
			let command_buffer = context.device.allocate_command_buffers(&allocate_info).unwrap()[0];
			let image_available =
				context.device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).unwrap();
			let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
			let in_flight = context.device.create_fence(&fence_info, None).unwrap();
			Self { command_buffer, image_available, in_flight }
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe {
			context.device.destroy_semaphore(self.image_available, None);
			context.device.destroy_fence(self.in_flight, None);
		}
	}
}
