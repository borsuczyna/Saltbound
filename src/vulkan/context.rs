//! Instance, physical device selection, logical device and queue creation.

use std::ffi::{c_void, CStr};

use ash::{ext, khr, vk, Device, Entry, Instance};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::Window;

/// Owns the core Vulkan objects shared by every other subsystem.
pub struct VulkanContext {
	pub entry: Entry,
	pub instance: Instance,
	pub physical_device: vk::PhysicalDevice,
	pub device: Device,
	pub queue: vk::Queue,
	pub queue_family: u32,
	pub surface: vk::SurfaceKHR,
	pub surface_loader: khr::surface::Instance,
	pub swapchain_loader: khr::swapchain::Device,
	pub memory_properties: vk::PhysicalDeviceMemoryProperties,
	pub device_properties: vk::PhysicalDeviceProperties,
	pub timestamp_period_ns: f32,
	debug_utils: Option<(ext::debug_utils::Instance, vk::DebugUtilsMessengerEXT)>,
}

unsafe extern "system" fn debug_callback(
	severity: vk::DebugUtilsMessageSeverityFlagsEXT,
	_kind: vk::DebugUtilsMessageTypeFlagsEXT,
	data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
	_user: *mut c_void,
) -> vk::Bool32 {
	let message = CStr::from_ptr((*data).p_message).to_string_lossy();
	if severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR) {
		eprintln!("[vulkan error] {message}");
	} else {
		eprintln!("[vulkan warning] {message}");
	}
	vk::FALSE
}

impl VulkanContext {
	pub fn new(window: &Window, enable_validation: bool) -> Self {
		unsafe {
			let entry = Entry::load().expect("Vulkan loader not found");
			let validation_name = c"VK_LAYER_KHRONOS_validation";
			let validation_available = enable_validation
				&& entry
					.enumerate_instance_layer_properties()
					.unwrap_or_default()
					.iter()
					.any(|layer| layer.layer_name_as_c_str().ok() == Some(validation_name));

			let mut extensions = ash_window::enumerate_required_extensions(
				window.display_handle().unwrap().as_raw(),
			)
			.unwrap()
			.to_vec();
			if validation_available {
				extensions.push(ext::debug_utils::NAME.as_ptr());
			}
			let layers = [validation_name.as_ptr()];

			let app_info = vk::ApplicationInfo::default()
				.application_name(c"Saltbound")
				.api_version(vk::API_VERSION_1_3);
			let mut instance_info = vk::InstanceCreateInfo::default()
				.application_info(&app_info)
				.enabled_extension_names(&extensions);
			if validation_available {
				instance_info = instance_info.enabled_layer_names(&layers);
			}
			let instance = entry.create_instance(&instance_info, None).unwrap();

			let debug_utils = validation_available.then(|| {
				let loader = ext::debug_utils::Instance::new(&entry, &instance);
				let info = vk::DebugUtilsMessengerCreateInfoEXT::default()
					.message_severity(
						vk::DebugUtilsMessageSeverityFlagsEXT::ERROR
							| vk::DebugUtilsMessageSeverityFlagsEXT::WARNING,
					)
					.message_type(
						vk::DebugUtilsMessageTypeFlagsEXT::GENERAL
							| vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION,
					)
					.pfn_user_callback(Some(debug_callback));
				let messenger = loader.create_debug_utils_messenger(&info, None).unwrap();
				(loader, messenger)
			});

			let surface = ash_window::create_surface(
				&entry,
				&instance,
				window.display_handle().unwrap().as_raw(),
				window.window_handle().unwrap().as_raw(),
				None,
			)
			.unwrap();
			let surface_loader = khr::surface::Instance::new(&entry, &instance);

			let (physical_device, queue_family) =
				Self::pick_physical_device(&instance, &surface_loader, surface);
			let device_properties = instance.get_physical_device_properties(physical_device);
			println!(
				"GPU: {}",
				device_properties.device_name_as_c_str().unwrap().to_string_lossy()
			);

			let device = Self::create_device(&instance, physical_device, queue_family);
			let queue = device.get_device_queue(queue_family, 0);
			let swapchain_loader = khr::swapchain::Device::new(&instance, &device);
			let memory_properties = instance.get_physical_device_memory_properties(physical_device);

			Self {
				entry,
				instance,
				physical_device,
				device,
				queue,
				queue_family,
				surface,
				surface_loader,
				swapchain_loader,
				memory_properties,
				timestamp_period_ns: device_properties.limits.timestamp_period,
				device_properties,
				debug_utils,
			}
		}
	}

	/// Prefers a discrete GPU (the dedicated NVIDIA card on hybrid laptops).
	unsafe fn pick_physical_device(
		instance: &Instance,
		surface_loader: &khr::surface::Instance,
		surface: vk::SurfaceKHR,
	) -> (vk::PhysicalDevice, u32) {
		let mut best: Option<(u32, vk::PhysicalDevice, u32)> = None;
		for device in instance.enumerate_physical_devices().unwrap() {
			let properties = instance.get_physical_device_properties(device);
			let families = instance.get_physical_device_queue_family_properties(device);
			let family = families.iter().enumerate().find(|(index, family)| {
				family.queue_flags.contains(vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE)
					&& surface_loader
						.get_physical_device_surface_support(device, *index as u32, surface)
						.unwrap_or(false)
			});
			let Some((family_index, _)) = family else { continue };
			let mut score = match properties.device_type {
				vk::PhysicalDeviceType::DISCRETE_GPU => 1000,
				vk::PhysicalDeviceType::INTEGRATED_GPU => 100,
				_ => 10,
			};
			let name = properties.device_name_as_c_str().unwrap().to_string_lossy().to_lowercase();
			if name.contains("nvidia") {
				score += 500;
			}
			if best.map_or(true, |(best_score, ..)| score > best_score) {
				best = Some((score, device, family_index as u32));
			}
		}
		let (_, device, family) = best.expect("no suitable Vulkan device");
		(device, family)
	}

	unsafe fn create_device(
		instance: &Instance,
		physical_device: vk::PhysicalDevice,
		queue_family: u32,
	) -> Device {
		let priorities = [1.0];
		let queue_infos = [vk::DeviceQueueCreateInfo::default()
			.queue_family_index(queue_family)
			.queue_priorities(&priorities)];
		let extensions = [khr::swapchain::NAME.as_ptr()];
		let features = vk::PhysicalDeviceFeatures::default()
			.shader_storage_image_extended_formats(true)
			// The simulation core indexes its image arrays with push constants (sim_images.glsl).
			.shader_sampled_image_array_dynamic_indexing(true)
			.shader_storage_image_array_dynamic_indexing(true)
			.sampler_anisotropy(true)
			// The forest floor scans are block compressed at startup (src/renderer/litter/floor).
			.texture_compression_bc(true)
			.fragment_stores_and_atomics(true)
			.vertex_pipeline_stores_and_atomics(true)
			// Vegetation: one indirect call draws every model and level, each from its own range of
			// the visible list (src/renderer/flora).
			.multi_draw_indirect(true)
			.draw_indirect_first_instance(true)
			.shader_int64(false);
		let mut features13 = vk::PhysicalDeviceVulkan13Features::default()
			.dynamic_rendering(true)
			.synchronization2(true)
			// glslc lowers `discard` to OpDemoteToHelperInvocation for Vulkan 1.3 targets (core feature).
			.shader_demote_to_helper_invocation(true);
		let mut features12 = vk::PhysicalDeviceVulkan12Features::default()
			.timeline_semaphore(true)
			.host_query_reset(true);
		let info = vk::DeviceCreateInfo::default()
			.queue_create_infos(&queue_infos)
			.enabled_extension_names(&extensions)
			.enabled_features(&features)
			.push_next(&mut features13)
			.push_next(&mut features12);
		instance.create_device(physical_device, &info, None).unwrap()
	}

	/// Finds a memory type index matching the requirement bits and property flags.
	pub fn find_memory_type(
		&self,
		type_bits: u32,
		properties: vk::MemoryPropertyFlags,
	) -> u32 {
		self.try_find_memory_type(type_bits, properties).expect("no compatible memory type")
	}

	/// The first memory type of `type_bits` with all of `properties`, if there is one.
	pub fn try_find_memory_type(&self, type_bits: u32, properties: vk::MemoryPropertyFlags) -> Option<u32> {
		(0..self.memory_properties.memory_type_count).find(|&index| {
			type_bits & (1 << index) != 0
				&& self.memory_properties.memory_types[index as usize]
					.property_flags
					.contains(properties)
		})
	}
}

impl Drop for VulkanContext {
	fn drop(&mut self) {
		unsafe {
			self.device.device_wait_idle().ok();
			self.device.destroy_device(None);
			self.surface_loader.destroy_surface(self.surface, None);
			if let Some((loader, messenger)) = self.debug_utils.take() {
				loader.destroy_debug_utils_messenger(messenger, None);
			}
			self.instance.destroy_instance(None);
		}
	}
}
