//! Image creation (2D, 2D array, 3D) with dedicated device memory and a default view.

use ash::vk;

use super::context::VulkanContext;

pub struct ImageDesc {
	pub width: u32,
	pub height: u32,
	pub depth: u32,
	pub layers: u32,
	pub format: vk::Format,
	pub usage: vk::ImageUsageFlags,
	/// Number of mip levels (1 = no mip chain).
	pub mip_levels: u32,
}

impl ImageDesc {
	/// Returns the description with a full or partial mip chain of `mip_levels` levels.
	pub fn with_mips(mut self, mip_levels: u32) -> Self {
		self.mip_levels = mip_levels;
		self
	}

	pub fn new_2d(width: u32, height: u32, format: vk::Format, usage: vk::ImageUsageFlags) -> Self {
		Self { width, height, depth: 1, layers: 1, format, usage, mip_levels: 1 }
	}

	pub fn new_2d_array(
		width: u32,
		height: u32,
		layers: u32,
		format: vk::Format,
		usage: vk::ImageUsageFlags,
	) -> Self {
		Self { width, height, depth: 1, layers, format, usage, mip_levels: 1 }
	}

	pub fn new_3d(size: u32, format: vk::Format, usage: vk::ImageUsageFlags) -> Self {
		Self { width: size, height: size, depth: size, layers: 1, format, usage, mip_levels: 1 }
	}
}

pub struct Image {
	pub image: vk::Image,
	/// Mip level 0 only: used for storage images and single-level sampling.
	pub view: vk::ImageView,
	/// Whole mip chain: used for trilinear / anisotropic sampling (equals `view` without mips).
	pub sampled_view: vk::ImageView,
	pub memory: vk::DeviceMemory,
	pub format: vk::Format,
	pub width: u32,
	pub height: u32,
	pub depth: u32,
	pub layers: u32,
	pub mip_levels: u32,
	pub aspect: vk::ImageAspectFlags,
}

impl Image {
	/// `#[track_caller]`: the profiler groups GPU memory by the file that asked for it.
	#[track_caller]
	pub fn new(context: &VulkanContext, desc: &ImageDesc) -> Self {
		let is_3d = desc.depth > 1;
		let is_depth = matches!(desc.format, vk::Format::D32_SFLOAT | vk::Format::D16_UNORM);
		let aspect = if is_depth { vk::ImageAspectFlags::DEPTH } else { vk::ImageAspectFlags::COLOR };
		unsafe {
			let info = vk::ImageCreateInfo::default()
				.image_type(if is_3d { vk::ImageType::TYPE_3D } else { vk::ImageType::TYPE_2D })
				.format(desc.format)
				.extent(vk::Extent3D { width: desc.width, height: desc.height, depth: desc.depth })
				.mip_levels(desc.mip_levels)
				.array_layers(desc.layers)
				.samples(vk::SampleCountFlags::TYPE_1)
				.tiling(vk::ImageTiling::OPTIMAL)
				.usage(desc.usage)
				.initial_layout(vk::ImageLayout::UNDEFINED);
			let image = context.device.create_image(&info, None).unwrap();
			let requirements = context.device.get_image_memory_requirements(image);
			let allocate_info = vk::MemoryAllocateInfo::default()
				.allocation_size(requirements.size)
				.memory_type_index(context.find_memory_type(
					requirements.memory_type_bits,
					vk::MemoryPropertyFlags::DEVICE_LOCAL,
				));
			let memory = context.device.allocate_memory(&allocate_info, None).unwrap();
			context.device.bind_image_memory(image, memory, 0).unwrap();
			let location = std::panic::Location::caller();
			crate::profiler::memory::track_allocation(vk::Handle::as_raw(memory), requirements.size, crate::profiler::memory::AllocationKind::Image, location);

			let view_type = if is_3d {
				vk::ImageViewType::TYPE_3D
			} else if desc.layers > 1 {
				vk::ImageViewType::TYPE_2D_ARRAY
			} else {
				vk::ImageViewType::TYPE_2D
			};
			let view_info = vk::ImageViewCreateInfo::default()
				.image(image)
				.view_type(view_type)
				.format(desc.format)
				.subresource_range(vk::ImageSubresourceRange {
					aspect_mask: aspect,
					base_mip_level: 0,
					level_count: 1,
					base_array_layer: 0,
					layer_count: desc.layers,
				});
			let view = context.device.create_image_view(&view_info, None).unwrap();
			let sampled_view = if desc.mip_levels > 1 {
				let mut full_info = view_info;
				full_info.subresource_range.level_count = desc.mip_levels;
				context.device.create_image_view(&full_info, None).unwrap()
			} else {
				view
			};
			Self {
				image,
				view,
				sampled_view,
				memory,
				format: desc.format,
				width: desc.width,
				height: desc.height,
				depth: desc.depth,
				layers: desc.layers,
				mip_levels: desc.mip_levels,
				aspect,
			}
		}
	}

	pub fn subresource_range(&self) -> vk::ImageSubresourceRange {
		vk::ImageSubresourceRange {
			aspect_mask: self.aspect,
			base_mip_level: 0,
			level_count: self.mip_levels,
			base_array_layer: 0,
			layer_count: self.layers,
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe {
			if self.sampled_view != self.view {
				context.device.destroy_image_view(self.sampled_view, None);
			}
			context.device.destroy_image_view(self.view, None);
			context.device.destroy_image(self.image, None);
			context.device.free_memory(self.memory, None);
			crate::profiler::memory::track_free(vk::Handle::as_raw(self.memory));
		}
	}
}
