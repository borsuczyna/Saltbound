//! Swapchain creation and recreation.

use ash::vk;

use super::context::VulkanContext;

pub struct Swapchain {
	pub handle: vk::SwapchainKHR,
	pub images: Vec<vk::Image>,
	pub views: Vec<vk::ImageView>,
	pub format: vk::Format,
	pub extent: vk::Extent2D,
}

impl Swapchain {
	pub fn new(context: &VulkanContext, width: u32, height: u32, old: vk::SwapchainKHR) -> Self {
		unsafe {
			let capabilities = context
				.surface_loader
				.get_physical_device_surface_capabilities(context.physical_device, context.surface)
				.unwrap();
			let formats = context
				.surface_loader
				.get_physical_device_surface_formats(context.physical_device, context.surface)
				.unwrap();
			let surface_format = formats
				.iter()
				.find(|f| f.format == vk::Format::B8G8R8A8_UNORM)
				.copied()
				.unwrap_or(formats[0]);
			let extent = if capabilities.current_extent.width != u32::MAX {
				capabilities.current_extent
			} else {
				vk::Extent2D {
					width: width.clamp(capabilities.min_image_extent.width, capabilities.max_image_extent.width),
					height: height.clamp(capabilities.min_image_extent.height, capabilities.max_image_extent.height),
				}
			};
			let mut image_count = (capabilities.min_image_count + 1).max(3);
			if capabilities.max_image_count > 0 {
				image_count = image_count.min(capabilities.max_image_count);
			}
			let present_modes = context
				.surface_loader
				.get_physical_device_surface_present_modes(context.physical_device, context.surface)
				.unwrap();
			let present_mode = if present_modes.contains(&vk::PresentModeKHR::IMMEDIATE) {
				vk::PresentModeKHR::IMMEDIATE
			} else {
				vk::PresentModeKHR::FIFO
			};
			let info = vk::SwapchainCreateInfoKHR::default()
				.surface(context.surface)
				.min_image_count(image_count)
				.image_format(surface_format.format)
				.image_color_space(surface_format.color_space)
				.image_extent(extent)
				.image_array_layers(1)
				.image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::STORAGE)
				.image_sharing_mode(vk::SharingMode::EXCLUSIVE)
				.pre_transform(capabilities.current_transform)
				.composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
				.present_mode(present_mode)
				.clipped(true)
				.old_swapchain(old);
			let handle = context.swapchain_loader.create_swapchain(&info, None).unwrap();
			let images = context.swapchain_loader.get_swapchain_images(handle).unwrap();
			let views = images
				.iter()
				.map(|&image| {
					let view_info = vk::ImageViewCreateInfo::default()
						.image(image)
						.view_type(vk::ImageViewType::TYPE_2D)
						.format(surface_format.format)
						.subresource_range(vk::ImageSubresourceRange {
							aspect_mask: vk::ImageAspectFlags::COLOR,
							base_mip_level: 0,
							level_count: 1,
							base_array_layer: 0,
							layer_count: 1,
						});
					context.device.create_image_view(&view_info, None).unwrap()
				})
				.collect();
			Self { handle, images, views, format: surface_format.format, extent }
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe {
			for &view in &self.views {
				context.device.destroy_image_view(view, None);
			}
			context.swapchain_loader.destroy_swapchain(self.handle, None);
		}
	}
}
