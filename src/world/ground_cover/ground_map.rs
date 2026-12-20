//! The ground map: the island's ground cover baked once per island into two RGBA8 textures over
//! the simulated domain (`shaders/common/ground_map.glsl`, bindings 190 and 191).
//!
//! - ground: r soil share, g soil depth / SOIL_DEPTH_RANGE, b canopy, a palm nearness;
//! - litter: r fine litter (leaflets, leaves, chips), g woody litter (twigs, branches, husks),
//!   b whole dry fronds, a coconuts.
//!
//! The litter channels are also the fuel load of the ground for a later fire (docs/ground_cover.md).

use glam::Vec2;
use rayon::prelude::*;

use super::ground_rules::{GroundRules, GroundSample, SOIL_DEPTH_RANGE};
use crate::world::island::Island;

/// Texels per side over the 160 m domain: 15.6 cm.
pub const GROUND_MAP_TEXELS: usize = 1024;

pub struct GroundMap {
	pub resolution: usize,
	pub domain: f32,
	pub ground: Vec<[u8; 4]>,
	pub litter: Vec<[u8; 4]>,
}

fn unorm(value: f32) -> u8 {
	(value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

impl GroundMap {
	/// Bakes the ground cover of `island` at `resolution` texels per side.
	pub fn bake(island: &Island, resolution: usize) -> Self {
		let domain = island.params.domain_size;
		let rules = GroundRules::new(island.params.seed);
		let cell = domain / resolution as f32;
		let mut ground = vec![[0u8; 4]; resolution * resolution];
		let mut litter = vec![[0u8; 4]; resolution * resolution];
		ground.par_chunks_mut(resolution).zip(litter.par_chunks_mut(resolution)).enumerate().for_each(
			|(row, (ground_row, litter_row))| {
				for column in 0..resolution {
					let point = Vec2::new(
						(column as f32 + 0.5) * cell - domain * 0.5,
						(row as f32 + 0.5) * cell - domain * 0.5,
					);
					let sample = rules.sample(island, point);
					ground_row[column] = Self::encode_ground(&sample);
					litter_row[column] = Self::encode_litter(&sample);
				}
			},
		);
		Self { resolution, domain, ground, litter }
	}

	fn encode_ground(sample: &GroundSample) -> [u8; 4] {
		[unorm(sample.soil), unorm(sample.depth / SOIL_DEPTH_RANGE), unorm(sample.canopy), unorm(sample.palms)]
	}

	fn encode_litter(sample: &GroundSample) -> [u8; 4] {
		[unorm(sample.fine), unorm(sample.woody), unorm(sample.fronds), unorm(sample.coconuts)]
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::world::island::IslandParams;

	fn island(seed: u32) -> Island {
		Island::new(IslandParams { seed, ..Default::default() })
	}

	#[test]
	fn baking_is_deterministic() {
		let first = GroundMap::bake(&island(7), 96);
		let second = GroundMap::bake(&island(7), 96);
		assert!(first.ground == second.ground && first.litter == second.litter);
		let other = GroundMap::bake(&island(8), 96);
		assert!(first.ground != other.ground, "another seed lays out other ground");
	}

	#[test]
	fn soil_lies_under_the_grove_and_never_in_the_sea() {
		let island = island(7);
		let map = GroundMap::bake(&island, 128);
		let mut grove_soil = 0.0;
		let mut grove_count = 0;
		for (index, texel) in map.ground.iter().enumerate() {
			let cell = map.domain / map.resolution as f32;
			let point = Vec2::new(
				((index % map.resolution) as f32 + 0.5) * cell - map.domain * 0.5,
				((index / map.resolution) as f32 + 0.5) * cell - map.domain * 0.5,
			);
			let shore = island.shore_distance(point);
			if shore < 0.0 {
				assert_eq!(texel[0], 0, "soil in the sea at {point:?}");
				assert_eq!(map.litter[index], [0; 4], "litter in the sea at {point:?}");
			}
			if island.grove_density(point) > 0.8 {
				grove_soil += texel[0] as f32 / 255.0;
				grove_count += 1;
			}
		}
		assert!(grove_count > 0, "the island has a closed grove");
		assert!(grove_soil / grove_count as f32 > 0.6, "soil under the closed grove");
	}
}
