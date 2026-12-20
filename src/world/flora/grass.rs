//! Tussocks of beach grass: a jittered grid over the island, kept where the grass likes it (in the
//! shade of the grove, on the dunes behind the beach, in clumps) and clear of trunks and rocks.
//! The blades themselves are built in the vertex shader (shaders/flora/grass_blade.glsl).

use glam::{Quat, Vec2, Vec3};

use super::placement::{clear_of_rocks, patches, site, PlantInstance, PlantingInput};
use super::random::{hash_unit, FloraRng};
use super::species::{models_of, PlantKind};

/// Grid spacing of the tussocks at density 1, metres.
const SPACING: f32 = 0.95;
const AREA: f32 = 96.0;

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// How much grass a point carries, 0..1.
fn grass_likes(shore: f32, grove: f32, point: Vec2) -> f32 {
	let dunes = smoothstep(5.5, 9.0, shore) * (0.4 + 0.3 * smoothstep(14.0, 24.0, shore));
	let shade = grove * 0.8;
	let clumps = (patches(point.x * 1.3 + 17.0, point.y * 1.3 - 9.0, 1.6) * 2.0 - 0.6).clamp(0.0, 1.0);
	(dunes.max(shade) * clumps).min(1.0)
}

pub fn plant_grass(input: &PlantingInput, plants: &[PlantInstance]) -> Vec<PlantInstance> {
	let specs: Vec<_> = input.library.models.iter().map(|model| model.spec).collect();
	let Some(&model) = models_of(&specs, PlantKind::Grass).first() else { return Vec::new() };
	let spacing = SPACING / input.density.clamp(0.05, 4.0).sqrt();
	let cells = (AREA / spacing).ceil() as i32;
	let mut rng = FloraRng::new(input.seed as u64 ^ 0x6a55_0001);
	let trunks: Vec<Vec2> = plants
		.iter()
		.filter(|plant| input.library.models[plant.model as usize].trunk.is_some())
		.map(|plant| Vec2::new(plant.position.x, plant.position.z))
		.collect();
	let mut grass = Vec::new();
	for j in 0..cells {
		for i in 0..cells {
			let jitter = Vec2::new(rng.unit(), rng.unit());
			let roll = rng.unit();
			let point = (Vec2::new(i as f32, j as f32) + jitter) * spacing - Vec2::splat(0.5 * AREA);
			let shore = input.island.shore_distance(point);
			if shore < 5.5 {
				continue;
			}
			let grove = input.island.grove_density(point);
			if roll > grass_likes(shore, grove, point) {
				continue;
			}
			let here = site(input.island, point);
			if here.slope > 0.6 || trunks.iter().any(|trunk| trunk.distance_squared(point) < 0.45 * 0.45) {
				continue;
			}
			if !clear_of_rocks(input.rocks, point, 0.15) {
				continue;
			}
			let lush = 0.75 + 0.5 * grove;
			grass.push(PlantInstance {
				model: model as u32,
				position: Vec3::new(point.x, here.height - 0.02, point.y),
				rotation: Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU)),
				scale: rng.range(0.7, 1.25) * lush,
				seed: hash_unit((i as u32).wrapping_mul(7919) ^ (j as u32).wrapping_mul(104_729) ^ input.seed),
			});
		}
	}
	grass
}
