//! Static beach inputs. The JPEGs contain material data, not sRGB display colour.
//! Keep the 4K grain signal separate from the smaller tangent/roughness map.
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Buffer, Image, VulkanContext};
use ash::vk;

pub struct Beach {
	pub minerals: Image,
	pub relief: Image,
	pub rest: Image,
}

fn decode(data: &[u8], side: usize, channels: usize) -> Vec<u8> {
	let mut decoder = jpeg_decoder::Decoder::new(data);
	let bytes = decoder.decode().expect("invalid embedded sand texture");
	let info = decoder.info().unwrap();
	assert_eq!(
		(info.width as usize, info.height as usize, bytes.len()),
		(side, side, side * side * channels)
	);
	bytes
}

// Box-filter linear data. XY stores signed tangent offsets encoded around 128,
// so unresolved slopes converge to the flat normal instead of flashing.
fn mip_chain(mut bytes: Vec<u8>, mut size: usize, stride: usize) -> (Vec<u8>, Vec<vk::BufferImageCopy>) {
	assert!(size.is_power_of_two());
	assert_eq!(bytes.len(), size * size * stride);
	bytes.reserve(bytes.len() / 3);
	let mut regions = Vec::new();
	let mut offset = 0;
	loop {
		regions.push(
			vk::BufferImageCopy::default()
				.buffer_offset(offset as u64)
				.image_subresource(
					vk::ImageSubresourceLayers::default()
						.aspect_mask(vk::ImageAspectFlags::COLOR)
						.mip_level(regions.len() as u32)
						.layer_count(1),
				)
				.image_extent(vk::Extent3D {
					width: size as u32,
					height: size as u32,
					depth: 1,
				}),
		);
		if size == 1 {
			break;
		}
		let row = size * stride;
		let next = bytes.len();
		for y in (0..size).step_by(2) {
			for x in (0..size).step_by(2) {
				for channel in 0..stride {
					let i = offset + y * row + x * stride + channel;
					let sum = bytes[i] as u16
						+ bytes[i + stride] as u16
						+ bytes[i + row] as u16
						+ bytes[i + row + stride] as u16;
					// Round ties to even to prevent a bias accumulating across mips.
					bytes.push(((sum + 1 + ((sum >> 2) & 1)) / 4) as u8);
				}
			}
		}
		offset = next;
		size /= 2;
	}
	(bytes, regions)
}

fn upload(ctx: &VulkanContext, pool: vk::CommandPool, data: Vec<u8>, size: u32, channels: usize) -> Image {
	let (bytes, regions) = mip_chain(data, size as usize, channels);
	let staging = Buffer::host(ctx, bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC);
	staging.write(0, &bytes);
	let format = if channels == 1 {
		vk::Format::R8_UNORM
	} else {
		vk::Format::R8G8B8A8_UNORM
	};
	let img = Image::new(
		ctx,
		&ImageDesc::new_2d(
			size,
			size,
			format,
			vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
		)
		.with_mips(regions.len() as u32),
	);
	submit_once(ctx, pool, |cmd| unsafe {
		transition_image(
			ctx,
			cmd,
			&img,
			vk::ImageLayout::UNDEFINED,
			vk::ImageLayout::TRANSFER_DST_OPTIMAL,
		);
		ctx.device.cmd_copy_buffer_to_image(
			cmd,
			staging.buffer,
			img.image,
			vk::ImageLayout::TRANSFER_DST_OPTIMAL,
			&regions,
		);
		transition_image(
			ctx,
			cmd,
			&img,
			vk::ImageLayout::TRANSFER_DST_OPTIMAL,
			vk::ImageLayout::GENERAL,
		);
	});
	staging.destroy(ctx);
	img
}

impl Beach {
	pub fn new(ctx: &VulkanContext, pool: vk::CommandPool, resolution: u32) -> Self {
		let gray = decode(include_bytes!("../../assets/sand/minerals.jpg"), 4096, 1);
		let minerals = upload(ctx, pool, gray, 4096, 1);
		let rgb = decode(include_bytes!("../../assets/sand/relief.jpg"), 2048, 3);
		let mut rgba = Vec::with_capacity(2048 * 2048 * 4);
		for texel in rgb.chunks_exact(3) {
			rgba.extend_from_slice(texel);
			rgba.push(255);
		}
		let relief = upload(ctx, pool, rgba, 2048, 4);
		let rest = Image::new(
			ctx,
			&ImageDesc::new_2d(
				resolution,
				resolution,
				vk::Format::R32_SFLOAT,
				vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
			),
		);
		Self { minerals, relief, rest }
	}

	pub fn destroy(&self, ctx: &VulkanContext) {
		self.minerals.destroy(ctx);
		self.relief.destroy(ctx);
		self.rest.destroy(ctx);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn mip_channels_are_independent_and_unbiased() {
		let mut rgba = Vec::new();
		for value in [0, 0, 1, 1] {
			rgba.extend_from_slice(&[126 + value, 127 + value, 180, 255]);
		}
		let (chain, levels) = mip_chain(rgba, 2, 4);
		assert_eq!(levels[1].buffer_offset, 16);
		assert_eq!(&chain[16..], &[126, 128, 180, 255]);
	}

	#[test]
	fn embedded_maps_and_mip_offsets() {
		let gray = decode(include_bytes!("../../assets/sand/minerals.jpg"), 4096, 1);
		let (chain, levels) = mip_chain(gray, 4096, 1);
		assert_eq!(levels.len(), 13);
		assert!(levels.iter().all(|l| l.buffer_offset % 4 == 0));
		assert_eq!(levels.last().unwrap().buffer_offset as usize + 1, chain.len());
		let rgb = decode(include_bytes!("../../assets/sand/relief.jpg"), 2048, 3);
		let mut sums = [0u64; 3];
		for p in rgb.chunks_exact(3) {
			for i in 0..3 {
				sums[i] += p[i] as u64;
			}
		}
		for sum in sums {
			assert!((110..145).contains(&(sum / (2048 * 2048))));
		}
	}
}
