//! Procedural generation of the sandy tropical island (deterministic per seed).

use glam::Vec2;
use rayon::prelude::*;

use super::noise::Noise;

/// Parameters of the generated island, all in meters.
#[derive(Clone, Copy)]
pub struct IslandParams {
	pub seed: u32,
	pub domain_size: f32,
	pub radius: f32,
	pub max_height: f32,
	pub sand_depth: f32,
}

impl Default for IslandParams {
	fn default() -> Self {
		Self { seed: 7, domain_size: 160.0, radius: 31.0, max_height: 4.2, sand_depth: 3.0 }
	}
}

pub struct Island {
	pub params: IslandParams,
	noise: Noise,
	warp_noise: Noise,
	dune_noise: Noise,
	bar_noise: Noise,
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// Smooth maximum with blend width `k` (metres).
fn smooth_max(a: f32, b: f32, k: f32) -> f32 {
	let h = ((a - b) / k * 0.5 + 0.5).clamp(0.0, 1.0);
	b + (a - b) * h + k * h * (1.0 - h) * 0.5
}

impl Island {
	pub fn new(params: IslandParams) -> Self {
		let seed = params.seed;
		Self {
			params,
			noise: Noise::new(seed),
			warp_noise: Noise::new(seed ^ 0x1111),
			dune_noise: Noise::new(seed ^ 0x2222),
			bar_noise: Noise::new(seed ^ 0x3333),
		}
	}

	/// Signed distance to the shoreline in metres (positive inland), warped for an organic outline.
	fn shore_distance(&self, point: Vec2) -> f32 {
		let warp = Vec2::new(
			self.warp_noise.fbm(point * 0.022, 4),
			self.warp_noise.fbm(point * 0.022 + Vec2::splat(41.0), 4),
		) * 14.0;
		let warped = point + warp;
		let stretch = Vec2::new(1.0, 0.72);
		let outline = 1.0 + 0.28 * self.noise.fbm(warped * 0.035, 3);
		let radial = (warped * stretch).length();
		(self.params.radius * outline - radial) * 0.8
	}

	/// Sand surface height in metres at a world position.
	pub fn height(&self, point: Vec2) -> f32 {
		let distance = self.shore_distance(point);
		let params = &self.params;

		if distance <= 0.0 {
			let offshore = -distance;
			let bars = self.bar_noise.fbm(point * 0.18, 3) * 0.12 * smoothstep(0.0, 12.0, offshore);
			return -(0.075 * offshore + 0.0013 * offshore * offshore) + bars;
		}

		let inland = (distance / 17.0).clamp(0.0, 1.0);
		let beach = 0.078 * distance;
		let ridges = self.dune_noise.ridged(point * 0.03 + Vec2::splat(9.0), 3);
		let rolling = self.dune_noise.fbm(point * 0.035 + Vec2::splat(3.0), 4) * 0.5 + 0.5;
		let dune_field = 0.3 * ridges + 0.7 * rolling;
		let dune_mask = smoothstep(0.25, 0.85, inland);
		let broad = self.dune_noise.fbm(point * 0.02, 3) * 0.5 + 0.5;
		let dunes = params.max_height * dune_mask * (0.3 + 0.55 * dune_field) * (0.6 + 0.4 * broad);
		let mut elevation = smooth_max(beach.min(1.1), dunes, 1.4);
		elevation = elevation.min(params.max_height);
		elevation + 0.06 * self.dune_noise.fbm(point * 0.5, 2) * smoothstep(0.2, 3.0, elevation)
	}

	/// Initial terrain texels: r = height, g = moisture, b = disturbance, a = bedrock.
	pub fn generate(&self, resolution: usize) -> Vec<[f32; 4]> {
		let size = self.params.domain_size;
		let cell = size / resolution as f32;
		let sand_depth = self.params.sand_depth;
		let mut texels = vec![[0.0f32; 4]; resolution * resolution];
		texels.par_chunks_mut(resolution).enumerate().for_each(|(row, line)| {
			for (column, texel) in line.iter_mut().enumerate() {
				let point = Vec2::new(
					(column as f32 + 0.5) * cell - size * 0.5,
					(row as f32 + 0.5) * cell - size * 0.5,
				);
				let height = self.height(point);
				let moisture = if height < 0.15 {
					1.0
				} else {
					(-(height - 0.15) / 0.55).exp() * 0.85 + 0.03
				};
				*texel = [height, moisture, 0.0, height - sand_depth];
			}
		});
		texels
	}

	/// A spawn point on the shore plus the direction facing the open sea.
	pub fn find_spawn(&self) -> (Vec2, Vec2) {
		let direction = Vec2::new(-0.8, 0.6).normalize();
		let mut radius = 70.0;
		while radius > 0.0 {
			let point = direction * radius;
			if self.height(point) > 0.35 {
				return (point, direction);
			}
			radius -= 0.25;
		}
		(Vec2::ZERO, direction)
	}
}
