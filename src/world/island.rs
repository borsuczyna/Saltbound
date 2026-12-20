//! Procedural generation of the sandy tropical island (deterministic per seed).
//!
//! Layering (all C1-continuous, no creased noise): signed shore distance -> beach berm ->
//! wind-shaped dunes -> soft undulation -> faint grain; offshore a sloping shelf with bars.

use glam::Vec2;
use rayon::prelude::*;

use super::coast::Coast;
use super::dunes::DuneField;
use super::noise::Noise;
use super::seabed::Seabed;
use super::vegetation::VegetationZones;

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
		Self { seed: 7, domain_size: 160.0, radius: 34.0, max_height: 4.2, sand_depth: 3.0 }
	}
}

pub struct Island {
	pub params: IslandParams,
	coast: Coast,
	vegetation: VegetationZones,
	dunes: DuneField,
	seabed: Seabed,
	undulation_noise: Noise,
	grain_noise: Noise,
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// Sand height at which the spawn point sits: a few metres above the waterline.
const SPAWN_HEIGHT: f32 = 0.21;

impl Island {
	pub fn new(params: IslandParams) -> Self {
		let seed = params.seed;
		let coast = Coast::new(seed, params.radius);
		let dunes = DuneField::new(seed, &coast, params.radius, params.max_height);
		Self {
			params,
			vegetation: VegetationZones::new(seed),
			coast,
			dunes,
			seabed: Seabed::new(seed),
			undulation_noise: Noise::new(seed ^ 0x9999),
			grain_noise: Noise::new(seed ^ 0xaaaa),
		}
	}

	/// Signed distance (m) to the waterline, positive on land.
	pub fn shore_distance(&self, point: Vec2) -> f32 {
		self.coast.shore_distance(point)
	}

	/// Density of the palm grove, 0 (open beach) .. 1 (closed canopy); shared by plants and ground cover.
	pub fn grove_density(&self, point: Vec2) -> f32 {
		self.vegetation.grove_density(&self.coast, point)
	}

	/// Sand surface height in metres at a world position.
	pub fn height(&self, point: Vec2) -> f32 {
		let distance = self.coast.shore_distance(point);
		let slope = self.coast.beach_slope(point);

		if distance <= 0.0 {
			return self.seabed.height(point, -distance, slope);
		}

		// Beach berm: starts at the beach slope and saturates smoothly towards the backshore.
		let berm_limit = 1.15;
		let berm = berm_limit * (1.0 - (-slope * distance / berm_limit).exp());

		let inland = smoothstep(7.0, 22.0, distance);
		let dunes = self.dunes.height(point) * inland;

		// Broad natural variation of the back-beach and subtle small hollows.
		let broad = self.undulation_noise.fbm(point * 0.045, 3);
		let calm = smoothstep(0.25, 0.9, berm);
		let undulation = 0.22 * broad * calm;

		let grain = 0.025 * self.grain_noise.fbm(point * 0.35, 2) * smoothstep(0.1, 0.6, berm);
		(berm + dunes + undulation + grain).min(self.params.max_height)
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
		let direction = super::coast::SPAWN_DIRECTION.normalize();
		let mut radius = 70.0;
		while radius > 0.0 {
			let point = direction * radius;
			if self.height(point) > SPAWN_HEIGHT {
				return (point, direction);
			}
			radius -= 0.25;
		}
		(Vec2::ZERO, direction)
	}
}
