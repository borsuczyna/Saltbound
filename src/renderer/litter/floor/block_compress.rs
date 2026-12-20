//! Block compression of the forest floor maps at startup: BC1 colour with a BC4 alpha (BC3) and two
//! BC4 channels (BC5). Fast bounding-box encoders (the axis of the colour box follows the sign of the
//! channel covariances, the box is inset by a sixteenth); good enough for photographed ground, where
//! the blocks are noisy and the eye does not see the endpoints.

use rayon::prelude::*;

/// Bytes of one BC3 or BC5 block (4 x 4 texels).
pub const BLOCK_BYTES: usize = 16;

/// Blocks per side of a level of `side` texels.
pub fn blocks_per_side(side: usize) -> usize {
	side.div_ceil(4)
}

/// The 4 x 4 texels of block (bx, by) of an image with `channels` bytes per texel; repeats the edge
/// texels of levels smaller than a block.
fn gather(texels: &[u8], side: usize, channels: usize, bx: usize, by: usize, out: &mut [[u8; 4]; 16]) {
	for row in 0..4 {
		for column in 0..4 {
			let x = (bx * 4 + column).min(side - 1);
			let y = (by * 4 + row).min(side - 1);
			let at = (y * side + x) * channels;
			let mut texel = [0u8; 4];
			texel[..channels].copy_from_slice(&texels[at..at + channels]);
			out[row * 4 + column] = texel;
		}
	}
}

fn to_565(color: [f32; 3]) -> u16 {
	let r = (color[0].clamp(0.0, 255.0) * 31.0 / 255.0).round() as u16;
	let g = (color[1].clamp(0.0, 255.0) * 63.0 / 255.0).round() as u16;
	let b = (color[2].clamp(0.0, 255.0) * 31.0 / 255.0).round() as u16;
	(r << 11) | (g << 5) | b
}

fn from_565(packed: u16) -> [f32; 3] {
	let r = ((packed >> 11) & 31) as f32;
	let g = ((packed >> 5) & 63) as f32;
	let b = (packed & 31) as f32;
	[r * 255.0 / 31.0, g * 255.0 / 63.0, b * 255.0 / 31.0]
}

/// Endpoints from the box of the colours: its diagonal that follows them (the channels that fall
/// where the widest channel rises are flipped), inset by a sixteenth.
fn box_endpoints(block: &[[u8; 4]; 16]) -> ([f32; 3], [f32; 3]) {
	let mut low = [255.0f32; 3];
	let mut high = [0.0f32; 3];
	let mut mean = [0.0f32; 3];
	for texel in block {
		for c in 0..3 {
			let value = texel[c] as f32;
			low[c] = low[c].min(value);
			high[c] = high[c].max(value);
			mean[c] += value / 16.0;
		}
	}
	let widest = (0..3).max_by(|&a, &b| (high[a] - low[a]).total_cmp(&(high[b] - low[b]))).unwrap();
	for c in 0..3 {
		if c == widest {
			continue;
		}
		let covariance: f32 = block.iter().map(|t| (t[c] as f32 - mean[c]) * (t[widest] as f32 - mean[widest])).sum();
		if covariance < 0.0 {
			std::mem::swap(&mut low[c], &mut high[c]);
		}
	}
	for c in 0..3 {
		let inset = (high[c] - low[c]) / 16.0;
		high[c] -= inset;
		low[c] += inset;
	}
	(high, low)
}

/// Weight of the first endpoint in each of the four palette entries.
const COLOR_WEIGHTS: [f32; 4] = [1.0, 0.0, 2.0 / 3.0, 1.0 / 3.0];

/// The nearest palette entry of every texel for the 565 endpoints, and the squared error.
fn color_indices(block: &[[u8; 4]; 16], first: u16, second: u16) -> ([usize; 16], f32) {
	let (a, b) = (from_565(first), from_565(second));
	let palette = COLOR_WEIGHTS.map(|w| [0, 1, 2].map(|c| w * a[c] + (1.0 - w) * b[c]));
	let mut indices = [0usize; 16];
	let mut total = 0.0;
	for (i, texel) in block.iter().enumerate() {
		let mut best_error = f32::MAX;
		for (k, color) in palette.iter().enumerate() {
			let error: f32 = (0..3).map(|c| (texel[c] as f32 - color[c]).powi(2)).sum();
			if error < best_error {
				best_error = error;
				indices[i] = k;
			}
		}
		total += best_error;
	}
	(indices, total)
}

/// Least squares endpoints for fixed palette entries of the texels.
fn refit(block: &[[u8; 4]; 16], indices: &[usize; 16]) -> Option<([f32; 3], [f32; 3])> {
	let (mut aa, mut ab, mut bb) = (0.0f32, 0.0f32, 0.0f32);
	let mut ax = [0.0f32; 3];
	let mut bx = [0.0f32; 3];
	for (texel, &index) in block.iter().zip(indices) {
		let w = COLOR_WEIGHTS[index];
		aa += w * w;
		ab += w * (1.0 - w);
		bb += (1.0 - w) * (1.0 - w);
		for c in 0..3 {
			ax[c] += w * texel[c] as f32;
			bx[c] += (1.0 - w) * texel[c] as f32;
		}
	}
	let determinant = aa * bb - ab * ab;
	if determinant.abs() < 1e-4 {
		return None;
	}
	let first = [0, 1, 2].map(|c| (ax[c] * bb - bx[c] * ab) / determinant);
	let second = [0, 1, 2].map(|c| (bx[c] * aa - ax[c] * ab) / determinant);
	Some((first, second))
}

fn color_bytes(first: u16, second: u16, indices: &[usize; 16]) -> [u8; 8] {
	let packed = indices.iter().enumerate().fold(0u32, |word, (i, &k)| word | (k as u32) << (2 * i));
	let mut bytes = [0u8; 8];
	bytes[..2].copy_from_slice(&first.to_le_bytes());
	bytes[2..4].copy_from_slice(&second.to_le_bytes());
	bytes[4..].copy_from_slice(&packed.to_le_bytes());
	bytes
}

/// The endpoints in the four colour mode (first above second), or None when they are equal.
fn ordered(first: [f32; 3], second: [f32; 3]) -> Option<(u16, u16)> {
	let (a, b) = (to_565(first), to_565(second));
	match a.cmp(&b) {
		std::cmp::Ordering::Greater => Some((a, b)),
		std::cmp::Ordering::Less => Some((b, a)),
		std::cmp::Ordering::Equal => None,
	}
}

/// BC1 colour block (always the four colour mode) of the rgb of `block`: box endpoints, then one
/// least squares refit kept when it lowers the error.
fn encode_color(block: &[[u8; 4]; 16]) -> [u8; 8] {
	let (high, low) = box_endpoints(block);
	let Some((first, second)) = ordered(high, low) else {
		let packed = to_565(high);
		return color_bytes(packed, packed, &[0; 16]);
	};
	let (indices, error) = color_indices(block, first, second);
	if let Some((a, b)) = refit(block, &indices).and_then(|(a, b)| ordered(a, b)) {
		let (refit_indices, refit_error) = color_indices(block, a, b);
		if refit_error < error {
			return color_bytes(a, b, &refit_indices);
		}
	}
	color_bytes(first, second, &indices)
}

/// BC4 block (the eight value mode) of channel `channel` of `block`.
fn encode_channel(block: &[[u8; 4]; 16], channel: usize) -> [u8; 8] {
	let values: Vec<u8> = block.iter().map(|texel| texel[channel]).collect();
	let high = *values.iter().max().unwrap();
	let low = *values.iter().min().unwrap();
	let mut bytes = [0u8; 8];
	bytes[0] = high;
	bytes[1] = low;
	if high == low {
		return bytes;
	}
	let (a, b) = (high as f32, low as f32);
	let palette: [f32; 8] = std::array::from_fn(|k| match k {
		0 => a,
		1 => b,
		_ => ((8 - k) as f32 * a + (k - 1) as f32 * b) / 7.0,
	});
	let mut indices = 0u64;
	for (i, &value) in values.iter().enumerate() {
		let best = (0..8).min_by(|&x, &y| (palette[x] - value as f32).abs().total_cmp(&(palette[y] - value as f32).abs())).unwrap();
		indices |= (best as u64) << (3 * i);
	}
	bytes[2..].copy_from_slice(&indices.to_le_bytes()[..6]);
	bytes
}

/// Encodes every block of a level in parallel; `encode` turns the texels of one block into its bytes.
fn encode_level(texels: &[u8], side: usize, channels: usize, encode: impl Fn(&[[u8; 4]; 16]) -> [u8; 16] + Sync) -> Vec<u8> {
	assert_eq!(texels.len(), side * side * channels);
	let blocks = blocks_per_side(side);
	let mut out = vec![0u8; blocks * blocks * BLOCK_BYTES];
	out.par_chunks_mut(blocks * BLOCK_BYTES).enumerate().for_each(|(by, row)| {
		let mut block = [[0u8; 4]; 16];
		for bx in 0..blocks {
			gather(texels, side, channels, bx, by, &mut block);
			row[bx * BLOCK_BYTES..(bx + 1) * BLOCK_BYTES].copy_from_slice(&encode(&block));
		}
	});
	out
}

/// BC3 of RGBA8 texels: BC4 alpha block, then the BC1 colour block.
pub fn encode_bc3(rgba: &[u8], side: usize) -> Vec<u8> {
	encode_level(rgba, side, 4, |block| {
		let mut bytes = [0u8; 16];
		bytes[..8].copy_from_slice(&encode_channel(block, 3));
		bytes[8..].copy_from_slice(&encode_color(block));
		bytes
	})
}

/// BC5 of RG8 texels: red block, then green block.
pub fn encode_bc5(rg: &[u8], side: usize) -> Vec<u8> {
	encode_level(rg, side, 2, |block| {
		let mut bytes = [0u8; 16];
		bytes[..8].copy_from_slice(&encode_channel(block, 0));
		bytes[8..].copy_from_slice(&encode_channel(block, 1));
		bytes
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn decode_channel(bytes: &[u8]) -> [f32; 16] {
		let (a, b) = (bytes[0] as f32, bytes[1] as f32);
		let mut word = [0u8; 8];
		word[..6].copy_from_slice(&bytes[2..8]);
		let indices = u64::from_le_bytes(word);
		std::array::from_fn(|i| {
			let k = ((indices >> (3 * i)) & 7) as usize;
			match k {
				0 => a,
				1 => b,
				_ if bytes[0] > bytes[1] => ((8 - k) as f32 * a + (k - 1) as f32 * b) / 7.0,
				_ => a,
			}
		})
	}

	fn decode_color(bytes: &[u8]) -> [[f32; 3]; 16] {
		let first = u16::from_le_bytes([bytes[0], bytes[1]]);
		let second = u16::from_le_bytes([bytes[2], bytes[3]]);
		let (a, b) = (from_565(first), from_565(second));
		let palette = [a, b, [0, 1, 2].map(|c| (2.0 * a[c] + b[c]) / 3.0), [0, 1, 2].map(|c| (a[c] + 2.0 * b[c]) / 3.0)];
		let indices = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
		std::array::from_fn(|i| palette[((indices >> (2 * i)) & 3) as usize])
	}

	/// Ground-like texels: a gradient with brightness noise shared by the channels (light and shade)
	/// and a little noise of each channel.
	fn noisy_texels(side: usize, channels: usize) -> Vec<u8> {
		let mut state = 12345u32;
		let mut next = move || {
			state = state.wrapping_mul(1664525).wrapping_add(1013904223);
			(state >> 24) as f32 / 255.0
		};
		let mut texels = Vec::with_capacity(side * side * channels);
		for i in 0..side * side {
			let shade = (i % side) as f32 / side as f32 * 60.0 + 70.0 * next();
			for c in 0..channels {
				texels.push((40.0 + shade * (1.0 - 0.2 * c as f32) + 12.0 * next()) as u8);
			}
		}
		texels
	}

	#[test]
	fn bc5_round_trip_is_close() {
		let side = 16;
		let texels = noisy_texels(side, 2);
		let encoded = encode_bc5(&texels, side);
		assert_eq!(encoded.len(), 16 * BLOCK_BYTES);
		let mut worst = 0.0f32;
		for by in 0..4 {
			for bx in 0..4 {
				let block = &encoded[(by * 4 + bx) * BLOCK_BYTES..][..BLOCK_BYTES];
				for channel in 0..2 {
					let decoded = decode_channel(&block[channel * 8..]);
					for i in 0..16 {
						let source = texels[((by * 4 + i / 4) * side + bx * 4 + i % 4) * 2 + channel] as f32;
						worst = worst.max((decoded[i] - source).abs());
					}
				}
			}
		}
		assert!(worst <= 6.0, "BC4 error {worst}");
	}

	#[test]
	fn bc3_round_trip_is_close() {
		let side = 8;
		let texels = noisy_texels(side, 4);
		let encoded = encode_bc3(&texels, side);
		let mut total = 0.0f32;
		for by in 0..2 {
			for bx in 0..2 {
				let block = &encoded[(by * 2 + bx) * BLOCK_BYTES..][..BLOCK_BYTES];
				let colors = decode_color(&block[8..]);
				for i in 0..16 {
					let at = ((by * 4 + i / 4) * side + bx * 4 + i % 4) * 4;
					total += (0..3).map(|c| (colors[i][c] - texels[at + c] as f32).abs()).sum::<f32>();
				}
			}
		}
		let mean = total / (side * side * 3) as f32;
		assert!(mean < 7.0, "BC1 mean error {mean}");
	}

	/// The colour of the photographed scans survives BC1 within a few levels on average.
	#[test]
	fn scans_compress_faithfully() {
		for set in &super::super::sets::FLOOR_SETS {
			let (rgb, full) = super::super::texels::decode(set.albedo, 3);
			let side = 256;
			let rgba: Vec<u8> = (0..side * side)
				.flat_map(|i| {
					let at = ((i / side) * full + i % side) * 3;
					[rgb[at], rgb[at + 1], rgb[at + 2], 255]
				})
				.collect();
			let encoded = encode_bc3(&rgba, side);
			let blocks = blocks_per_side(side);
			let mut total = 0.0f32;
			for by in 0..blocks {
				for bx in 0..blocks {
					let colors = decode_color(&encoded[(by * blocks + bx) * BLOCK_BYTES + 8..]);
					for i in 0..16 {
						let at = ((by * 4 + i / 4) * side + bx * 4 + i % 4) * 4;
						total += (0..3).map(|c| (colors[i][c] - rgba[at + c] as f32).abs()).sum::<f32>();
					}
				}
			}
			let mean = total / (side * side * 3) as f32;
			assert!(mean < 5.0, "{}: BC1 mean error {mean}", set.name);
		}
	}

	#[test]
	fn levels_smaller_than_a_block_repeat_their_edge() {
		let encoded = encode_bc5(&[10, 200, 10, 200, 10, 200, 10, 200], 2);
		assert_eq!(encoded.len(), BLOCK_BYTES);
		assert_eq!(decode_channel(&encoded[..8])[15], 10.0);
		assert_eq!(decode_channel(&encoded[8..])[0], 200.0);
	}
}
