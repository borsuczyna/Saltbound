//! Heap sizes, and with VK_EXT_memory_budget the process's usage and budget per heap.

use ash::vk;

use crate::profiler::memory::HeapBudget;
use crate::vulkan::VulkanContext;

pub struct MemoryBudget {
	supported: bool,
}

impl MemoryBudget {
	pub fn new(context: &VulkanContext) -> Self {
		let extensions = unsafe { context.instance.enumerate_device_extension_properties(context.physical_device) };
		let supported = extensions
			.unwrap_or_default()
			.iter()
			.any(|extension| extension.extension_name_as_c_str() == Ok(ash::ext::memory_budget::NAME));
		Self { supported }
	}

	/// Reads the heaps (a cheap physical-device query).
	pub fn read(&self, context: &VulkanContext) -> Vec<HeapBudget> {
		let mut budget = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
		let memory = if self.supported {
			let mut properties = vk::PhysicalDeviceMemoryProperties2::default().push_next(&mut budget);
			unsafe { context.instance.get_physical_device_memory_properties2(context.physical_device, &mut properties) };
			properties.memory_properties
		} else {
			context.memory_properties
		};

		(0..memory.memory_heap_count as usize)
			.map(|index| {
				let heap = memory.memory_heaps[index];
				HeapBudget {
					device_local: heap.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL),
					size: heap.size,
					usage: if self.supported { budget.heap_usage[index] } else { 0 },
					budget: if self.supported { budget.heap_budget[index] } else { 0 },
				}
			})
			.collect()
	}
}
