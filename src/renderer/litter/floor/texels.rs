//! The texels of one forest floor set: decoded from its three embedded JPEGs, filtered into a mip
//! chain and quantised into the three maps the GPU samples.
//!
//! - colour (RGBA8, sRGB colour and linear height), filtered in linear light;
//! - normal (RG8, tangent x and y of the renormalised mean normal, OpenGL convention);
//! - surface (RG8, roughness and ambient occlusion). The roughness of a coarser level grows with the
//!   spread of the normals it averages (Toksvig), so distant litter turns rougher instead of flat.

use rayon::prelude::*;

/// One texel in filtering precision: linear colour, height, mean normal (not renormalised),
/// roughness, occlusion.
#[derive(Clone, Copy, Default)]
struct Texel {
	color: [f32; 3],
	height: f32,
	normal: [f32; 3],
	roughness: f32,
	occlusion: f32,
}

/// The three maps of one level, ready for block compression.
pub struct LevelMaps {
	pub side: usize,
	pub color: Vec<u8>,
	pub normal: Vec<u8>,
	pub surface: Vec<u8>,
}

/// Mean of the finest level: what the far ground and the GI see.
#[derive(Clone, Copy, Default, Debug)]
pub struct FloorMeans {
	pub color: [f32; 3],
	pub height: f32,
	pub roughness: f32,
	pub occlusion: f32,
}

pub fn decode(data: &[u8], channels: usize) -> (Vec<u8>, usize) {
	let mut decoder = jpeg_decoder::Decoder::new(data);
	let bytes = decoder.decode().expect("invalid embedded forest floor texture");
	let info = decoder.info().unwrap();
	let side = info.width as usize;
	assert_eq!((info.width, info.height), (info.height, info.width), "forest floor maps are square");
	assert!(side.is_power_of_two());
	assert_eq!(bytes.len(), side * side * channels);
	(bytes, side)
}

fn srgb_to_linear(value: u8) -> f32 {
	let v = value as f32 / 255.0;
	if v <= 0.04045 {
		v / 12.92
	} else {
		((v + 0.055) / 1.055).powf(2.4)
	}
}

fn linear_to_srgb(value: f32) -> u8 {
	let v = value.clamp(0.0, 1.0);
	let encoded = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
	(encoded * 255.0).round() as u8
}

fn unorm(value: f32) -> u8 {
	(value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn signed(value: f32) -> u8 {
	unorm(value * 0.5 + 0.5)
}

/// The decoded images of the finest level: albedo (sRGB), normal and surface (height, roughness,
/// occlusion), three bytes per texel each.
struct Finest<'a> {
	albedo: &'a [u8],
	normal: &'a [u8],
	surface: &'a [u8],
	side: usize,
}

impl Finest<'_> {
	fn texel(&self, index: usize, lut: &[f32]) -> Texel {
		let (a, n, s) = (&self.albedo[index * 3..], &self.normal[index * 3..], &self.surface[index * 3..]);
		let raw = [0, 1, 2].map(|c| n[c] as f32 / 127.5 - 1.0);
		let length = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2]).sqrt().max(1e-4);
		Texel {
			color: [lut[a[0] as usize], lut[a[1] as usize], lut[a[2] as usize]],
			height: s[0] as f32 / 255.0,
			normal: raw.map(|c| c / length),
			roughness: s[1] as f32 / 255.0,
			occlusion: s[2] as f32 / 255.0,
		}
	}

	/// The finest level as it is stored: no filtering, so straight from the bytes.
	fn maps(&self) -> LevelMaps {
		let count = self.side * self.side;
		let mut color = Vec::with_capacity(count * 4);
		let mut normal = Vec::with_capacity(count * 2);
		let mut surface = Vec::with_capacity(count * 2);
		for index in 0..count {
			let (a, n, s) = (&self.albedo[index * 3..], &self.normal[index * 3..], &self.surface[index * 3..]);
			color.extend_from_slice(&[a[0], a[1], a[2], s[0]]);
			normal.extend_from_slice(&[n[0], n[1]]);
			surface.extend_from_slice(&[s[1], s[2]]);
		}
		LevelMaps { side: self.side, color, normal, surface }
	}

	/// The second level in filtering precision.
	fn reduced(&self) -> Vec<Texel> {
		let lut: Vec<f32> = (0..=255u8).map(srgb_to_linear).collect();
		let (side, half) = (self.side, self.side / 2);
		(0..half * half)
			.into_par_iter()
			.map(|index| {
				let (x, y) = (index % half * 2, index / half * 2);
				let quad = [y * side + x, y * side + x + 1, (y + 1) * side + x, (y + 1) * side + x + 1];
				mean(quad.map(|at| self.texel(at, &lut)))
			})
			.collect()
	}
}

fn mean(quad: [Texel; 4]) -> Texel {
	let mut sum = Texel::default();
	for t in quad {
		for c in 0..3 {
			sum.color[c] += t.color[c] / 4.0;
			sum.normal[c] += t.normal[c] / 4.0;
		}
		sum.height += t.height / 4.0;
		sum.roughness += t.roughness / 4.0;
		sum.occlusion += t.occlusion / 4.0;
	}
	sum
}

/// The next coarser level: the mean of every 2 x 2 texels.
fn reduce(level: &[Texel], side: usize) -> Vec<Texel> {
	let half = side / 2;
	(0..half * half)
		.into_par_iter()
		.map(|index| {
			let (x, y) = (index % half * 2, index / half * 2);
			mean([level[y * side + x], level[y * side + x + 1], level[(y + 1) * side + x], level[(y + 1) * side + x + 1]])
		})
		.collect()
}

/// Quantises a filtered level; its roughness widens by the spread of the normals it averages.
fn quantise(level: &[Texel], side: usize) -> LevelMaps {
	let mut color = Vec::with_capacity(level.len() * 4);
	let mut normal = Vec::with_capacity(level.len() * 2);
	let mut surface = Vec::with_capacity(level.len() * 2);
	for t in level {
		color.extend(t.color.map(linear_to_srgb));
		color.push(unorm(t.height));
		let length = (t.normal[0] * t.normal[0] + t.normal[1] * t.normal[1] + t.normal[2] * t.normal[2]).sqrt().max(1e-4);
		normal.push(signed(t.normal[0] / length));
		normal.push(signed(t.normal[1] / length));
		let alpha = t.roughness * t.roughness;
		let spread = ((1.0 - length) / length).clamp(0.0, 1.0);
		let roughness = (alpha * alpha + spread).sqrt().sqrt().clamp(t.roughness, 1.0);
		surface.push(unorm(roughness));
		surface.push(unorm(t.occlusion));
	}
	LevelMaps { side, color, normal, surface }
}

/// Every level of a set, finest first, and its means.
pub fn mip_levels(albedo: &[u8], normal: &[u8], surface: &[u8], side: usize) -> (Vec<LevelMaps>, FloorMeans) {
	assert!(side >= 2 && side.is_power_of_two());
	let finest = Finest { albedo, normal, surface, side };
	let mut levels = vec![finest.maps()];
	let mut level = finest.reduced();
	let mut size = side / 2;
	levels.push(quantise(&level, size));
	while size > 1 {
		level = reduce(&level, size);
		size /= 2;
		levels.push(quantise(&level, size));
	}
	let last = level[0];
	let means = FloorMeans {
		color: last.color,
		height: last.height,
		roughness: last.roughness,
		occlusion: last.occlusion,
	};
	(levels, means)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn srgb_round_trip() {
		for value in [0u8, 1, 10, 54, 128, 200, 255] {
			assert_eq!(linear_to_srgb(srgb_to_linear(value)), value);
		}
	}

	#[test]
	fn chain_reaches_one_texel_and_widens_roughness() {
		let side = 4;
		let albedo = vec![128u8; side * side * 3];
		// Normals tilted alternately left and right: the mean is flat but rougher.
		let normal: Vec<u8> = (0..side * side).flat_map(|i| if i % 2 == 0 { [200u8, 128, 220] } else { [56, 128, 220] }).collect();
		let surface = vec![[100u8, 120, 255]; side * side].concat();
		let (levels, means) = mip_levels(&albedo, &normal, &surface, side);
		assert_eq!(levels.iter().map(|l| l.side).collect::<Vec<_>>(), vec![4, 2, 1]);
		assert_eq!(levels[2].normal[0], 128);
		assert!(levels[1].surface[0] > levels[0].surface[0]);
		assert!((means.height - 100.0 / 255.0).abs() < 1e-3);
	}
}
