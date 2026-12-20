//! Buffer creation with dedicated device memory.

use ash::vk;

use super::context::VulkanContext;

pub struct Buffer {
	pub buffer: vk::Buffer,
	pub memory: vk::DeviceMemory,
	pub size: vk::DeviceSize,
	/// Persistent mapping for host-visible buffers, null otherwise.
	pub mapped: *mut u8,
}

impl Buffer {
	pub fn new(
		context: &VulkanContext,
		size: vk::DeviceSize,
		usage: vk::BufferUsageFlags,
		properties: vk::MemoryPropertyFlags,
	) -> Self {
		unsafe {
			let info = vk::BufferCreateInfo::default().size(size).usage(usage);
			let buffer = context.device.create_buffer(&info, None).unwrap();
			let requirements = context.device.get_buffer_memory_requirements(buffer);
			let allocate_info = vk::MemoryAllocateInfo::default()
				.allocation_size(requirements.size)
				.memory_type_index(context.find_memory_type(requirements.memory_type_bits, properties));
			let memory = context.device.allocate_memory(&allocate_info, None).unwrap();
			context.device.bind_buffer_memory(buffer, memory, 0).unwrap();
			let mapped = if properties.contains(vk::MemoryPropertyFlags::HOST_VISIBLE) {
				context
					.device
					.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
					.unwrap() as *mut u8
			} else {
				std::ptr::null_mut()
			};
			Self { buffer, memory, size, mapped }
		}
	}

	/// Host-visible, coherent buffer (uniforms, uploads, readback).
	pub fn host(context: &VulkanContext, size: vk::DeviceSize, usage: vk::BufferUsageFlags) -> Self {
		Self::new(
			context,
			size,
			usage,
			vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
		)
	}

	/// Device-local buffer.
	pub fn device_local(
		context: &VulkanContext,
		size: vk::DeviceSize,
		usage: vk::BufferUsageFlags,
	) -> Self {
		Self::new(context, size, usage, vk::MemoryPropertyFlags::DEVICE_LOCAL)
	}

	/// Copies raw bytes into a mapped buffer at the given offset.
	pub fn write(&self, offset: usize, bytes: &[u8]) {
		assert!(!self.mapped.is_null() && offset + bytes.len() <= self.size as usize);
		unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.mapped.add(offset), bytes.len()) };
	}

	pub fn read_slice<T: bytemuck::Pod>(&self, count: usize) -> &[T] {
		assert!(!self.mapped.is_null());
		unsafe { std::slice::from_raw_parts(self.mapped as *const T, count) }
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe {
			context.device.destroy_buffer(self.buffer, None);
			context.device.free_memory(self.memory, None);
		}
	}
}
