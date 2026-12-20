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
}

impl ImageDesc {
	pub fn new_2d(width: u32, height: u32, format: vk::Format, usage: vk::ImageUsageFlags) -> Self {
		Self { width, height, depth: 1, layers: 1, format, usage }
	}

	pub fn new_2d_array(
		width: u32,
		height: u32,
		layers: u32,
		format: vk::Format,
		usage: vk::ImageUsageFlags,
	) -> Self {
		Self { width, height, depth: 1, layers, format, usage }
	}

	pub fn new_3d(size: u32, format: vk::Format, usage: vk::ImageUsageFlags) -> Self {
		Self { width: size, height: size, depth: size, layers: 1, format, usage }
	}
}

pub struct Image {
	pub image: vk::Image,
	pub view: vk::ImageView,
	pub memory: vk::DeviceMemory,
	pub format: vk::Format,
	pub width: u32,
	pub height: u32,
	pub depth: u32,
	pub layers: u32,
	pub aspect: vk::ImageAspectFlags,
}

impl Image {
	pub fn new(context: &VulkanContext, desc: &ImageDesc) -> Self {
		let is_3d = desc.depth > 1;
		let is_depth = matches!(desc.format, vk::Format::D32_SFLOAT | vk::Format::D16_UNORM);
		let aspect = if is_depth { vk::ImageAspectFlags::DEPTH } else { vk::ImageAspectFlags::COLOR };
		unsafe {
			let info = vk::ImageCreateInfo::default()
				.image_type(if is_3d { vk::ImageType::TYPE_3D } else { vk::ImageType::TYPE_2D })
				.format(desc.format)
				.extent(vk::Extent3D { width: desc.width, height: desc.height, depth: desc.depth })
				.mip_levels(1)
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
			Self {
				image,
				view,
				memory,
				format: desc.format,
				width: desc.width,
				height: desc.height,
				depth: desc.depth,
				layers: desc.layers,
				aspect,
			}
		}
	}

	pub fn subresource_range(&self) -> vk::ImageSubresourceRange {
		vk::ImageSubresourceRange {
			aspect_mask: self.aspect,
			base_mip_level: 0,
			level_count: 1,
			base_array_layer: 0,
			layer_count: self.layers,
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe {
			context.device.destroy_image_view(self.view, None);
			context.device.destroy_image(self.image, None);
			context.device.free_memory(self.memory, None);
		}
	}
}
