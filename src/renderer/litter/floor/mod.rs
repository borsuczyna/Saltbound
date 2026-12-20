//! Photographed forest floor under the palm grove (bindings 199-201): three CC0 scans decoded at
//! startup, filtered into mip chains, block compressed and uploaded as layers of three texture
//! arrays. The terrain blends them by the ground map (shaders/terrain/floor), the litter meshes take
//! their colours from the same scans. The palm bark (src/renderer/flora/bark_textures.rs) goes
//! through the same encoding and upload (`encode_set`, `upload_maps`).

mod block_compress;
mod sets;
mod texels;

use ash::vk;
use rayon::prelude::*;

use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Buffer, Image, VulkanContext};
use block_compress::{blocks_per_side, encode_bc3, encode_bc5, BLOCK_BYTES};
use sets::FLOOR_SETS;
use texels::{decode, mip_levels, FloorMeans, LevelMaps};

pub const FLOOR_LAYERS: usize = FLOOR_SETS.len();

/// What the shaders need of every layer besides its texels (GroundParams.floorLayers).
#[derive(Clone, Copy, Debug)]
pub struct FloorLayerInfo {
	pub means: FloorMeans,
	pub tile: f32,
	pub relief: f32,
}

impl FloorLayerInfo {
	/// Two vec4: (mean linear colour, mean height), (mean roughness, mean occlusion, tile, relief).
	pub fn gpu_words(&self) -> [f32; 8] {
		let m = &self.means;
		[m.color[0], m.color[1], m.color[2], m.height, m.roughness, m.occlusion, self.tile, self.relief]
	}
}

pub struct FloorTextures {
	/// BC3 sRGB: colour and height (binding 199).
	pub albedo: Image,
	/// BC5: tangent normal x, y (binding 200).
	pub normal: Image,
	/// BC5: roughness, ambient occlusion (binding 201).
	pub surface: Image,
	/// Trilinear, 8x anisotropic, repeating.
	pub sampler: vk::Sampler,
	pub layers: [FloorLayerInfo; FLOOR_LAYERS],
}

/// The compressed levels of the three maps of one layer, finest first.
pub(crate) struct EncodedLayer {
	color: Vec<Vec<u8>>,
	normal: Vec<Vec<u8>>,
	surface: Vec<Vec<u8>>,
	sides: Vec<usize>,
	pub(crate) means: FloorMeans,
}

/// Decodes the three embedded JPEGs of a scan (colour, normal, surface; square, power of two), builds
/// their mip chains and block compresses every level.
pub(crate) fn encode_set(albedo: &[u8], normal: &[u8], surface: &[u8]) -> EncodedLayer {
	let (albedo, side) = decode(albedo, 3);
	let (normal, normal_side) = decode(normal, 3);
	let (surface, surface_side) = decode(surface, 3);
	assert_eq!((side, side), (normal_side, surface_side), "the maps of a forest floor set differ in size");
	let (levels, means) = mip_levels(&albedo, &normal, &surface, side);
	let encode = |level: &LevelMaps| (encode_bc3(&level.color, level.side), encode_bc5(&level.normal, level.side), encode_bc5(&level.surface, level.side));
	let mut layer = EncodedLayer { color: Vec::new(), normal: Vec::new(), surface: Vec::new(), sides: Vec::new(), means };
	for level in &levels {
		let (color, normal, surface) = encode(level);
		layer.color.push(color);
		layer.normal.push(normal);
		layer.surface.push(surface);
		layer.sides.push(level.side);
	}
	layer
}

/// One texture array from the levels `pick` takes of every layer.
fn upload_array(context: &VulkanContext, pool: vk::CommandPool, format: vk::Format, layers: &[EncodedLayer], pick: impl Fn(&EncodedLayer) -> &Vec<Vec<u8>>) -> Image {
	let sides = &layers[0].sides;
	let mut bytes = Vec::new();
	let mut regions = Vec::new();
	for (index, layer) in layers.iter().enumerate() {
		assert_eq!(&layer.sides, sides, "every forest floor layer has the same size");
		for (level, data) in pick(layer).iter().enumerate() {
			let side = sides[level];
			debug_assert_eq!(data.len(), blocks_per_side(side).pow(2) * BLOCK_BYTES);
			regions.push(
				vk::BufferImageCopy::default()
					.buffer_offset(bytes.len() as u64)
					.image_subresource(
						vk::ImageSubresourceLayers::default()
							.aspect_mask(vk::ImageAspectFlags::COLOR)
							.mip_level(level as u32)
							.base_array_layer(index as u32)
							.layer_count(1),
					)
					.image_extent(vk::Extent3D { width: side as u32, height: side as u32, depth: 1 }),
			);
			bytes.extend_from_slice(data);
		}
	}
	let side = sides[0] as u32;
	let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
	let image = Image::new(context, &ImageDesc::new_2d_array(side, side, layers.len() as u32, format, usage).with_mips(sides.len() as u32));
	let staging = Buffer::host(context, bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC);
	staging.write(0, &bytes);
	submit_once(context, pool, |command_buffer| unsafe {
		transition_image(context, command_buffer, &image, vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL);
		context.device.cmd_copy_buffer_to_image(command_buffer, staging.buffer, image.image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &regions);
		transition_image(context, command_buffer, &image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::GENERAL);
	});
	staging.destroy(context);
	image
}

/// The three texture arrays of `layers`, in their layer order: BC3 sRGB colour + height, BC5 normal,
/// BC5 roughness + occlusion.
pub(crate) fn upload_maps(context: &VulkanContext, pool: vk::CommandPool, layers: &[EncodedLayer]) -> (Image, Image, Image) {
	let albedo = upload_array(context, pool, vk::Format::BC3_SRGB_BLOCK, layers, |layer| &layer.color);
	let normal = upload_array(context, pool, vk::Format::BC5_UNORM_BLOCK, layers, |layer| &layer.normal);
	let surface = upload_array(context, pool, vk::Format::BC5_UNORM_BLOCK, layers, |layer| &layer.surface);
	(albedo, normal, surface)
}

/// Trilinear, 8x anisotropic, repeating.
pub(crate) fn create_sampler(context: &VulkanContext) -> vk::Sampler {
	let repeat = vk::SamplerAddressMode::REPEAT;
	let info = vk::SamplerCreateInfo::default()
		.mag_filter(vk::Filter::LINEAR)
		.min_filter(vk::Filter::LINEAR)
		.mipmap_mode(vk::SamplerMipmapMode::LINEAR)
		.address_mode_u(repeat)
		.address_mode_v(repeat)
		.address_mode_w(repeat)
		.anisotropy_enable(true)
		.max_anisotropy(8.0)
		.min_lod(0.0)
		.max_lod(vk::LOD_CLAMP_NONE);
	unsafe { context.device.create_sampler(&info, None).unwrap() }
}

impl FloorTextures {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool) -> Self {
		let started = std::time::Instant::now();
		let encoded: Vec<EncodedLayer> = FLOOR_SETS.par_iter().map(|set| encode_set(set.albedo, set.normal, set.surface)).collect();
		let (albedo, normal, surface) = upload_maps(context, pool, &encoded);
		let layers = std::array::from_fn(|index| FloorLayerInfo {
			means: encoded[index].means,
			tile: FLOOR_SETS[index].tile,
			relief: FLOOR_SETS[index].relief,
		});
		let names: Vec<&str> = FLOOR_SETS.iter().map(|set| set.name).collect();
		println!("[ground] forest floor {names:?} ready in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
		Self { albedo, normal, surface, sampler: create_sampler(context), layers }
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in [&self.albedo, &self.normal, &self.surface] {
			image.destroy(context);
		}
		unsafe { context.device.destroy_sampler(self.sampler, None) };
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The embedded scans decode, have the same size and plausible means (dark earth, no black or
	/// white images), and every level compresses to whole blocks.
	#[test]
	fn embedded_sets_decode_and_compress() {
		for set in &FLOOR_SETS {
			let layer = encode_set(set.albedo, set.normal, set.surface);
			assert_eq!(layer.sides[0], 2048, "{}", set.name);
			assert_eq!(*layer.sides.last().unwrap(), 1);
			for (level, side) in layer.sides.iter().enumerate() {
				assert_eq!(layer.color[level].len(), blocks_per_side(*side).pow(2) * BLOCK_BYTES);
			}
			let m = layer.means;
			assert!(m.color.iter().all(|c| (0.03..0.4).contains(c)), "{} colour {:?}", set.name, m.color);
			assert!((0.2..0.8).contains(&m.height) && (0.3..1.0).contains(&m.roughness), "{} {:?}", set.name, m);
		}
	}
}
