//! GPU buffers and images of the vegetation (bindings 180-188, 202-204, 206): plant geometry, instances,
//! models, the visible list, the frame state with the indirect draws, the bend field, the sun shadow
//! map (three layers: plants, two of rocks), the canopy map, how each plant stands on the ground, the
//! photographed palm bark and the plants that fell apart this frame.

use ash::vk;

use super::bark_textures::BarkTextures;
use super::canopy::CANOPY_RESOLUTION;
use super::gpu_layout::{
	DrawCommand, GpuInstance, GpuModel, BEND_CELLS, BEND_CELL_BYTES, GROUND_STATE_BYTES, HEADER_SIZE, MAX_INSTANCES, MAX_MODELS,
	SLOTS_PER_MODEL,
};
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Buffer, Image, VulkanContext};
use crate::world::flora::broken::BROKEN_BYTES;

pub const SHADOW_FORMAT: vk::Format = vk::Format::D16_UNORM;
/// Plants, then two rock layers (one finished, one rebuilt, see rock_shadow.rs).
pub const SHADOW_LAYERS: u32 = 3;
/// Bytes of an empty geometry buffer, before the plants are generated.
const PLACEHOLDER_SIZE: u64 = 256;

pub struct ShadowMap {
	pub image: Image,
	/// One 2D view per layer, for rendering.
	pub layers: [vk::ImageView; SHADOW_LAYERS as usize],
	pub resolution: u32,
}

pub struct FloraResources {
	pub vertices: Buffer,
	pub indices: Buffer,
	pub instances: Buffer,
	pub models: Buffer,
	pub visible: Buffer,
	/// Frame state followed by the indirect draw commands.
	pub frame: Buffer,
	pub bend: Buffer,
	/// Where each plant stands now: settled, or uprooted and lying (binding 188).
	pub ground: Buffer,
	/// Shrubs and tussocks that fell apart this frame, for the CPU (binding 206).
	pub broken: Buffer,
	pub shadow: ShadowMap,
	/// Comparison sampler of the shadow map (lit outside it).
	pub shadow_sampler: vk::Sampler,
	pub canopy: Image,
	/// The palm bark scan (bindings 202-204).
	pub bark: BarkTextures,
}

fn storage(context: &VulkanContext, size: u64, extra: vk::BufferUsageFlags) -> Buffer {
	let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST | extra;
	Buffer::device_local(context, size.max(PLACEHOLDER_SIZE), usage)
}

fn create_shadow_sampler(context: &VulkanContext) -> vk::Sampler {
	let info = vk::SamplerCreateInfo::default()
		.mag_filter(vk::Filter::LINEAR)
		.min_filter(vk::Filter::LINEAR)
		.address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
		.address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
		.address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
		.border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE)
		.compare_enable(true)
		.compare_op(vk::CompareOp::LESS_OR_EQUAL)
		.max_lod(0.0);
	unsafe { context.device.create_sampler(&info, None).unwrap() }
}

impl ShadowMap {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, resolution: u32) -> Self {
		let usage = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST;
		let image = Image::new(context, &ImageDesc::new_2d_array(resolution, resolution, SHADOW_LAYERS, SHADOW_FORMAT, usage));
		let layers = std::array::from_fn(|layer| {
			let info = vk::ImageViewCreateInfo::default()
				.image(image.image)
				.view_type(vk::ImageViewType::TYPE_2D)
				.format(SHADOW_FORMAT)
				.subresource_range(vk::ImageSubresourceRange {
					aspect_mask: vk::ImageAspectFlags::DEPTH,
					base_mip_level: 0,
					level_count: 1,
					base_array_layer: layer as u32,
					layer_count: 1,
				});
			unsafe { context.device.create_image_view(&info, None).unwrap() }
		});
		// Lit everywhere until the first frame draws into it; sampled in the read-only layout.
		submit_once(context, pool, |command_buffer| unsafe {
			use vk::ImageLayout as Layout;
			transition_image(context, command_buffer, &image, Layout::UNDEFINED, Layout::TRANSFER_DST_OPTIMAL);
			let far = vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 };
			context.device.cmd_clear_depth_stencil_image(command_buffer, image.image, Layout::TRANSFER_DST_OPTIMAL, &far, &[image.subresource_range()]);
			transition_image(context, command_buffer, &image, Layout::TRANSFER_DST_OPTIMAL, Layout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
		});
		Self { image, layers, resolution }
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for view in self.layers {
			unsafe { context.device.destroy_image_view(view, None) };
		}
		self.image.destroy(context);
	}
}

impl FloraResources {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, shadow_resolution: u32) -> Self {
		let instance_bytes = (MAX_INSTANCES * std::mem::size_of::<GpuInstance>()) as u64;
		let model_bytes = (MAX_MODELS * std::mem::size_of::<GpuModel>()) as u64;
		let draw_bytes = (MAX_MODELS * SLOTS_PER_MODEL * std::mem::size_of::<DrawCommand>()) as u64;
		let visible_bytes = (MAX_INSTANCES * SLOTS_PER_MODEL * 8) as u64;
		let bend_bytes = (BEND_CELLS * BEND_CELLS) as u64 * BEND_CELL_BYTES;
		let ground_bytes = MAX_INSTANCES as u64 * GROUND_STATE_BYTES;
		let canopy_usage = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST;
		let canopy = Image::new(context, &ImageDesc::new_2d(CANOPY_RESOLUTION, CANOPY_RESOLUTION, vk::Format::R8G8B8A8_UNORM, canopy_usage));
		let resources = Self {
			vertices: storage(context, PLACEHOLDER_SIZE, vk::BufferUsageFlags::empty()),
			indices: storage(context, PLACEHOLDER_SIZE, vk::BufferUsageFlags::INDEX_BUFFER),
			instances: storage(context, instance_bytes, vk::BufferUsageFlags::empty()),
			models: storage(context, model_bytes, vk::BufferUsageFlags::empty()),
			visible: storage(context, visible_bytes, vk::BufferUsageFlags::empty()),
			frame: storage(context, HEADER_SIZE + draw_bytes, vk::BufferUsageFlags::INDIRECT_BUFFER),
			bend: storage(context, bend_bytes, vk::BufferUsageFlags::empty()),
			ground: storage(context, ground_bytes, vk::BufferUsageFlags::empty()),
			broken: storage(context, BROKEN_BYTES, vk::BufferUsageFlags::TRANSFER_SRC),
			shadow: ShadowMap::new(context, pool, shadow_resolution),
			shadow_sampler: create_shadow_sampler(context),
			canopy,
			bark: BarkTextures::new(context, pool),
		};
		submit_once(context, pool, |command_buffer| unsafe {
			let device = &context.device;
			transition_image(context, command_buffer, &resources.canopy, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
			let open = vk::ClearColorValue { float32: [0.0; 4] };
			device.cmd_clear_color_image(command_buffer, resources.canopy.image, vk::ImageLayout::GENERAL, &open, &[resources.canopy.subresource_range()]);
			for buffer in [&resources.frame, &resources.bend, &resources.visible, &resources.ground, &resources.broken] {
				device.cmd_fill_buffer(command_buffer, buffer.buffer, 0, vk::WHOLE_SIZE, 0);
			}
		});
		resources
	}

	/// Replaces the plant geometry (once, when the library is first uploaded).
	pub fn set_geometry(&mut self, context: &VulkanContext, pool: vk::CommandPool, vertices: &[u8], indices: &[u8]) {
		self.vertices.destroy(context);
		self.indices.destroy(context);
		self.vertices = storage(context, vertices.len() as u64, vk::BufferUsageFlags::empty());
		self.indices = storage(context, indices.len() as u64, vk::BufferUsageFlags::INDEX_BUFFER);
		upload(context, pool, &self.vertices, vertices);
		upload(context, pool, &self.indices, indices);
	}

	/// Every plant stands where it was planted again (a new planting).
	pub fn clear_ground(&self, context: &VulkanContext, pool: vk::CommandPool) {
		submit_once(context, pool, |command_buffer| unsafe {
			context.device.cmd_fill_buffer(command_buffer, self.ground.buffer, 0, vk::WHOLE_SIZE, 0);
		});
	}

	/// A shadow map of another size (quality changed).
	pub fn resize_shadow(&mut self, context: &VulkanContext, pool: vk::CommandPool, resolution: u32) {
		self.shadow.destroy(context);
		self.shadow = ShadowMap::new(context, pool, resolution);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for buffer in [&self.vertices, &self.indices, &self.instances, &self.models, &self.visible, &self.frame, &self.bend, &self.ground, &self.broken] {
			buffer.destroy(context);
		}
		self.shadow.destroy(context);
		unsafe { context.device.destroy_sampler(self.shadow_sampler, None) };
		self.canopy.destroy(context);
		self.bark.destroy(context);
	}
}

/// Copies `bytes` to the start of a device buffer through a staging buffer; blocks until done.
pub fn upload(context: &VulkanContext, pool: vk::CommandPool, target: &Buffer, bytes: &[u8]) {
	if bytes.is_empty() {
		return;
	}
	let staging = Buffer::host(context, bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC);
	staging.write(0, bytes);
	submit_once(context, pool, |command_buffer| unsafe {
		let region = vk::BufferCopy::default().size(bytes.len() as u64);
		context.device.cmd_copy_buffer(command_buffer, staging.buffer, target.buffer, &[region]);
	});
	staging.destroy(context);
}
