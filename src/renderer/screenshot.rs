//! Developer screenshot capture (post-processed frame -> PNG).

use std::io::Write;

use ash::vk;

use super::Renderer;
use crate::vulkan::commands::submit_once;
use crate::vulkan::Buffer;

/// Converts an IEEE half float to f32.
fn half_to_float(bits: u16) -> f32 {
	let sign = ((bits >> 15) & 1) as u32;
	let exponent = ((bits >> 10) & 0x1f) as u32;
	let mantissa = (bits & 0x3ff) as u32;
	let value = match exponent {
		0 => (mantissa as f32) * 2f32.powi(-24),
		31 => return if sign == 1 { f32::NEG_INFINITY } else { f32::INFINITY },
		_ => (1.0 + mantissa as f32 / 1024.0) * 2f32.powi(exponent as i32 - 15),
	};
	if sign == 1 { -value } else { value }
}

fn crc32(data: &[u8]) -> u32 {
	let mut crc = 0xffff_ffffu32;
	for &byte in data {
		crc ^= byte as u32;
		for _ in 0..8 {
			crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
		}
	}
	!crc
}

fn adler32(data: &[u8]) -> u32 {
	let (mut a, mut b) = (1u32, 0u32);
	for &byte in data {
		a = (a + byte as u32) % 65521;
		b = (b + a) % 65521;
	}
	(b << 16) | a
}

fn write_chunk(output: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
	output.extend_from_slice(&(data.len() as u32).to_be_bytes());
	let mut body = kind.to_vec();
	body.extend_from_slice(data);
	output.extend_from_slice(&body);
	output.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// Encodes RGB8 pixels as an uncompressed (stored-deflate) PNG.
fn encode_png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
	let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
	for row in rgb.chunks(width as usize * 3) {
		raw.push(0);
		raw.extend_from_slice(row);
	}
	let mut zlib = vec![0x78, 0x01];
	let mut blocks = raw.chunks(65535).peekable();
	while let Some(block) = blocks.next() {
		zlib.push(blocks.peek().is_none() as u8);
		zlib.extend_from_slice(&(block.len() as u16).to_le_bytes());
		zlib.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
		zlib.extend_from_slice(block);
	}
	zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

	let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
	let mut header = Vec::new();
	header.extend_from_slice(&width.to_be_bytes());
	header.extend_from_slice(&height.to_be_bytes());
	header.extend_from_slice(&[8, 2, 0, 0, 0]);
	write_chunk(&mut png, b"IHDR", &header);
	write_chunk(&mut png, b"IDAT", &zlib);
	write_chunk(&mut png, b"IEND", &[]);
	png
}

impl Renderer {
	/// Blocks until the GPU is idle and writes the last presented frame to `path`.
	pub fn save_screenshot(&self, path: &str) {
		let (width, height) = (self.targets.width, self.targets.height);
		unsafe { self.context.device.device_wait_idle().unwrap() };
		let byte_count = (width * height * 8) as u64;
		let buffer = Buffer::readback(&self.context, byte_count, vk::BufferUsageFlags::TRANSFER_DST);
		submit_once(&self.context, self.pool, |command_buffer| unsafe {
			let region = vk::BufferImageCopy::default()
				.image_subresource(vk::ImageSubresourceLayers {
					aspect_mask: vk::ImageAspectFlags::COLOR,
					mip_level: 0,
					base_array_layer: 0,
					layer_count: 1,
				})
				.image_extent(vk::Extent3D { width, height, depth: 1 });
			self.context.device.cmd_copy_image_to_buffer(
				command_buffer,
				self.targets.post_a.image,
				vk::ImageLayout::GENERAL,
				buffer.buffer,
				&[region],
			);
		});
		let halves = buffer.read_slice::<u16>((width * height * 4) as usize);
		let mut rgb = Vec::with_capacity((width * height * 3) as usize);
		for texel in halves.chunks_exact(4) {
			for &channel in &texel[..3] {
				rgb.push((half_to_float(channel).clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
			}
		}
		buffer.destroy(&self.context);
		let png = encode_png(width, height, &rgb);
		std::fs::File::create(path).and_then(|mut file| file.write_all(&png)).expect("write screenshot");
		println!("screenshot saved: {path}");

		if std::env::var("SALTBOUND_SAND_AUDIT").is_ok_and(|value| value != "0") {
			crate::sim::sand::audit::print_volume_audit(&self.context, self.pool, &self.sim_resources.sand);
		}
	}

	/// Replaces the terrain (island regeneration) and resets all simulation state.
	pub fn reset_terrain(&mut self, terrain: &[[f32; 4]]) {
		unsafe { self.context.device.device_wait_idle().unwrap() };
		self.sim_resources.reset(&self.context, self.pool, terrain);
		self.simulation.parity = Default::default();
		self.simulation.reset_sand();
		self.taa.invalidate_history();
		self.global_illumination.invalidate_history();
		self.rocks.invalidate();
		for slot in &mut self.readbacks { slot.valid = false; }
	}
}
