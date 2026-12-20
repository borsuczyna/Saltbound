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
	/// `#[track_caller]`: the profiler groups GPU memory by the file that asked for it.
	#[track_caller]
	pub fn new(
		context: &VulkanContext,
		size: vk::DeviceSize,
		usage: vk::BufferUsageFlags,
		properties: vk::MemoryPropertyFlags,
	) -> Self {
		Self::with_preference(context, size, usage, properties, properties)
	}

	/// Like `new`, in memory with `preferred` properties where the device has such, otherwise with
	/// `properties`.
	#[track_caller]
	fn with_preference(
		context: &VulkanContext,
		size: vk::DeviceSize,
		usage: vk::BufferUsageFlags,
		properties: vk::MemoryPropertyFlags,
		preferred: vk::MemoryPropertyFlags,
	) -> Self {
		unsafe {
			let info = vk::BufferCreateInfo::default().size(size).usage(usage);
			let buffer = context.device.create_buffer(&info, None).unwrap();
			let requirements = context.device.get_buffer_memory_requirements(buffer);
			let memory_type = context
				.try_find_memory_type(requirements.memory_type_bits, preferred)
				.unwrap_or_else(|| context.find_memory_type(requirements.memory_type_bits, properties));
			let allocate_info = vk::MemoryAllocateInfo::default()
				.allocation_size(requirements.size)
				.memory_type_index(memory_type);
			let memory = context.device.allocate_memory(&allocate_info, None).unwrap();
			context.device.bind_buffer_memory(buffer, memory, 0).unwrap();
			let location = std::panic::Location::caller();
			crate::profiler::memory::track_allocation(vk::Handle::as_raw(memory), requirements.size, crate::profiler::memory::AllocationKind::Buffer, location);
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
	#[track_caller]
	pub fn host(context: &VulkanContext, size: vk::DeviceSize, usage: vk::BufferUsageFlags) -> Self {
		Self::new(
			context,
			size,
			usage,
			vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
		)
	}

	/// Host-visible, coherent buffer the CPU reads back from: cached where the device offers it.
	/// Reads from uncached (write-combined) memory are slow: a few hundred kB per frame cost
	/// milliseconds.
	#[track_caller]
	pub fn readback(context: &VulkanContext, size: vk::DeviceSize, usage: vk::BufferUsageFlags) -> Self {
		let coherent = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
		Self::with_preference(context, size, usage, coherent, coherent | vk::MemoryPropertyFlags::HOST_CACHED)
	}

	/// Device-local buffer.
	#[track_caller]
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
			crate::profiler::memory::track_free(vk::Handle::as_raw(self.memory));
		}
	}
}
