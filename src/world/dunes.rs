//! Wind-shaped dunes: scattered asymmetric mounds with a long gentle windward face and a
//! shorter, steeper lee face. Placement, size and orientation are deterministic per seed.

use glam::Vec2;

use super::coast::{Coast, SPAWN_DIRECTION};
use super::noise::Noise;

/// Direction the prevailing wind blows towards (from the spawn-side sea onto the island).
pub const WIND_DIRECTION: Vec2 = Vec2::new(0.86, -0.51);

const DUNE_COUNT: usize = 7;
/// Fraction of the dune length occupied by the lee face (steeper, shorter).
const LEE_FRACTION: f32 = 0.42;

struct Dune {
	center: Vec2,
	/// Unit vector along the wind-facing axis of this dune.
	axis: Vec2,
	length: f32,
	width: f32,
	height: f32,
}

pub struct DuneField {
	dunes: Vec<Dune>,
	crest_noise: Noise,
	/// Soft ceiling (m) for overlapping dunes so they merge instead of stacking.
	saturation: f32,
}

fn hash_unit(seed: u32, index: u32, channel: u32) -> f32 {
	let mut value = seed ^ index.wrapping_mul(0x9e37_79b1) ^ channel.wrapping_mul(0x85eb_ca6b);
	value ^= value >> 16;
	value = value.wrapping_mul(0x7feb_352d);
	value ^= value >> 15;
	value = value.wrapping_mul(0x846c_a68b);
	value ^= value >> 16;
	(value & 0x00ff_ffff) as f32 / 16_777_216.0
}

impl DuneField {
	/// Scatters dunes over the land, keeping the spawn beach clear.
	pub fn new(seed: u32, coast: &Coast, radius: f32, max_height: f32) -> Self {
		let mut dunes = Vec::new();
		let mut attempt = 0;
		while dunes.len() < DUNE_COUNT && attempt < 400 {
			attempt += 1;
			let angle = hash_unit(seed, attempt, 0) * std::f32::consts::TAU;
			let distance = radius * 0.8 * hash_unit(seed, attempt, 1).sqrt();
			let center = Vec2::new(angle.cos(), angle.sin()) * distance;
			let inland = coast.shore_distance(center);
			let spawn_side = center.normalize_or_zero().dot(SPAWN_DIRECTION.normalize());
			if inland < 11.0 || (spawn_side > 0.35 && inland < 24.0) {
				continue;
			}
			let turn = (hash_unit(seed, attempt, 2) - 0.5) * 0.9;
			let (sin, cos) = turn.sin_cos();
			let axis = Vec2::new(
				WIND_DIRECTION.x * cos - WIND_DIRECTION.y * sin,
				WIND_DIRECTION.x * sin + WIND_DIRECTION.y * cos,
			);
			let size = 0.6 + 0.4 * hash_unit(seed, attempt, 3);
			let tallness = 0.55 + 0.45 * hash_unit(seed, attempt, 4);
			dunes.push(Dune {
				center,
				axis,
				length: 20.0 + 14.0 * size,
				width: 10.0 + 8.0 * size * hash_unit(seed, attempt, 5).max(0.4),
				height: (max_height - 2.0) * tallness * (0.55 + 0.45 * size),
			});
		}
		Self { dunes, crest_noise: Noise::new(seed ^ 0x2222), saturation: max_height - 2.0 }
	}

	/// Summed dune elevation above the underlying beach (m), softly saturated.
	pub fn height(&self, point: Vec2) -> f32 {
		let mut total = 0.0;
		for dune in &self.dunes {
			let offset = point - dune.center;
			let along = offset.dot(dune.axis);
			let across = offset.dot(Vec2::new(-dune.axis.y, dune.axis.x));
			// Sinuous crest line: bend the cross-wind coordinate with low-frequency noise.
			let bend = 2.4 * self.crest_noise.fbm(point * 0.05, 2);
			let across_unit = (across + bend) / dune.width;
			if across_unit.abs() >= 1.0 {
				continue;
			}
			let lateral = 0.5 * (1.0 + (std::f32::consts::PI * across_unit).cos());
			// Windward face (t < 0) is long and gentle, lee face (t > 0) short and steep.
			let t = along / dune.length;
			let profile = if t <= 0.0 {
				if t <= -1.0 {
					0.0
				} else {
					0.5 * (1.0 + (std::f32::consts::PI * t).cos())
				}
			} else if t >= LEE_FRACTION {
				0.0
			} else {
				0.5 * (1.0 + (std::f32::consts::PI * t / LEE_FRACTION).cos())
			};
			total += dune.height * lateral * profile;
		}
		self.saturation * (1.0 - (-total / self.saturation).exp())
	}
}
