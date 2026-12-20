// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/world/scenes/lagoonFlora.ts

//! Where the plants of the island stand, chosen once per island (deterministic per seed): dart
//! throwing kind by kind, the tall ones first, as swash plants its lagoon. Every kind keeps a gap
//! to the trunks of its own layer (and a small one to any trunk) and likes a part of the ground,
//! in metres into the wood and from the water, which here come from the shared grove density and
//! shore distance (`Island::grove_density`, `Island::shore_distance`): palms in the grove and
//! along its edge leaning out over the sand towards the sea, a few young palms and many sea
//! hibiscus among them, naupaka as a thick hedge in front of the wood, in clumps inside it and
//! here and there on the open sand. Nothing
//! grows on steep sand, in the reach of the waves or out of a rock.

use std::collections::HashMap;

use glam::{Quat, Vec2, Vec3};

use super::library::FloraLibrary;
use super::random::{hash_unit, FloraRng};
use super::species::{models_of, PlantKind};
use crate::world::island::Island;
use crate::world::rocks::RockInstance;

/// One placed plant.
#[derive(Clone, Copy, Debug)]
pub struct PlantInstance {
	pub model: u32,
	/// Foot of the plant on the sand.
	pub position: Vec3,
	pub rotation: Quat,
	pub scale: f32,
	/// 0..1, varies colour and the phase of the wind.
	pub seed: f32,
}

/// A static collider along a palm trunk.
#[derive(Clone, Copy, Debug)]
pub struct TrunkCapsule {
	pub from: Vec3,
	pub to: Vec3,
	pub radius: f32,
}

#[derive(Default)]
pub struct FloraPlanting {
	pub plants: Vec<PlantInstance>,
	pub trunks: Vec<TrunkCapsule>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
	Canopy,
	Under,
	Ground,
}

/// The ground as the plants see it at a point.
#[derive(Clone, Copy)]
pub struct Site {
	pub point: Vec2,
	/// Metres into the wood (negative on the sand in front of it).
	pub wood: f32,
	/// Metres from the water.
	pub shore: f32,
	pub grove: f32,
	pub height: f32,
	pub slope: f32,
}

struct Kind {
	kind: PlantKind,
	/// Only these models of the kind (empty: all).
	names: &'static [&'static str],
	gap: f32,
	layer: Layer,
	scale: [f32; 2],
	tries: f32,
	/// Radians off the vertical: [at the edge of the wood, inside it].
	lean: Option<[f32; 2]>,
	likes: fn(&Site) -> f32,
}

/// Shore distance at which the grove is half dense (vegetation.rs fades it in from 9 to 20 m).
const WOOD_EDGE: f32 = 12.0;
/// Size of the planting square, metres (the island lies well inside it).
const PLANTING_SIZE: f32 = 100.0;
const CELL: f32 = 8.0;

fn band(value: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
	((value - a) / (b - a).max(1e-6)).clamp(0.0, 1.0) * (1.0 - ((value - c) / (d - c).max(1e-6)).clamp(0.0, 1.0))
}

/// Smooth patchiness 0..1 (swash `patches`): clumps of shrubs, open and dense parts of the wood.
pub fn patches(x: f32, z: f32, k: f32) -> f32 {
	0.5 + 0.25 * (x * 0.11 * k + (z * 0.07 * k).sin() * 2.1).sin() * (z * 0.13 * k + 1.3).sin()
		+ 0.25 * ((x + z) * 0.23 * k + (x * 0.19 * k).sin() * 1.7).sin()
}

/// Stretches of shore with many palms and stretches with few (swash `groves`).
fn groves(x: f32, z: f32) -> f32 {
	(patches(x + 40.0, z - 25.0, 0.42) * 2.2 - 0.6).clamp(0.15, 1.0)
}

const KINDS: &[Kind] = &[
	// Palms first: the grove, and the edge of it leaning out over the sand.
	Kind {
		kind: PlantKind::Palm,
		names: &[],
		gap: 4.2,
		layer: Layer::Canopy,
		scale: [0.78, 1.12],
		tries: 6.0,
		lean: Some([0.55, 0.08]),
		likes: |site| {
			if site.shore < 6.5 {
				return 0.0;
			}
			let edge = band(site.wood, -6.0, -2.5, 1.0, 5.0) * 0.9 * groves(site.point.x, site.point.y);
			edge.max(site.grove * 0.9)
		},
	},
	// A few young palms among the old ones and at the edge, with their skirts of dry fronds.
	Kind {
		kind: PlantKind::YoungPalm,
		names: &[],
		gap: 4.0,
		layer: Layer::Under,
		scale: [0.75, 1.1],
		tries: 0.9,
		lean: None,
		likes: |site| if site.shore < 7.0 { 0.0 } else { band(site.wood, -4.0, -1.0, 3.0, 9.0) * 0.25 + site.grove * 0.12 },
	},
	// Sea hibiscus where the wood opens up and along its edge.
	Kind {
		kind: PlantKind::Shrub,
		names: &["hibiscus", "hibiscus_tall"],
		gap: 2.8,
		layer: Layer::Under,
		scale: [0.8, 1.25],
		tries: 2.6,
		lean: None,
		likes: |site| if site.shore < 8.0 { 0.0 } else { band(site.wood, -3.0, 0.0, 5.0, 12.0) * 0.8 * (1.0 - 0.4 * site.grove) },
	},
	// Naupaka: a hedge in front of the wood, clumps inside it, single bushes on the open sand.
	Kind {
		kind: PlantKind::Shrub,
		names: &["naupaka_small", "naupaka_mound", "naupaka_wide"],
		gap: 1.35,
		layer: Layer::Ground,
		scale: [0.55, 1.35],
		tries: 3.2,
		lean: None,
		likes: |site| {
			if site.shore < 4.5 {
				return 0.0;
			}
			let clumps = (patches(site.point.x, site.point.y, 1.0) * 1.6 - 0.35).clamp(0.0, 1.0);
			let hedge = band(site.wood, -8.0, -4.5, 0.5, 4.0) * 0.95 * clumps;
			let wood = site.grove * 0.35 * clumps;
			let sand = band(site.shore, 4.5, 6.0, 9.0, 12.0) * 0.08;
			hedge.max(wood).max(sand)
		},
	},
];

/// What the planting reads besides the island.
pub struct PlantingInput<'a> {
	pub island: &'a Island,
	pub rocks: &'a [RockInstance],
	pub library: &'a FloraLibrary,
	pub seed: u32,
	/// Share of the plants planted, 1 = the reference look.
	pub density: f32,
}

pub fn site(island: &Island, point: Vec2) -> Site {
	let shore = island.shore_distance(point);
	let height = island.height(point);
	let step = 0.6;
	let gradient = Vec2::new(
		island.height(point + Vec2::X * step) - island.height(point - Vec2::X * step),
		island.height(point + Vec2::Y * step) - island.height(point - Vec2::Y * step),
	) / (2.0 * step);
	Site { point, wood: shore - WOOD_EDGE, shore, grove: island.grove_density(point), height, slope: gradient.length() }
}

/// Clear of every rock by `margin` metres beyond its radius.
pub fn clear_of_rocks(rocks: &[RockInstance], point: Vec2, margin: f32) -> bool {
	rocks.iter().all(|rock| Vec2::new(rock.center.x, rock.center.z).distance(point) > rock.radius * 0.85 + margin)
}

struct Placed {
	point: Vec2,
	gap: f32,
	layer: Layer,
}

#[derive(Default)]
struct Neighbours {
	cells: HashMap<(i32, i32), Vec<Placed>>,
}

impl Neighbours {
	fn key(point: Vec2) -> (i32, i32) {
		((point.x / CELL).floor() as i32, (point.y / CELL).floor() as i32)
	}

	fn crowded(&self, point: Vec2, gap: f32, layer: Layer) -> bool {
		let (i, j) = Self::key(point);
		for a in -1..=1 {
			for b in -1..=1 {
				let Some(list) = self.cells.get(&(i + a, j + b)) else { continue };
				for other in list {
					let keep = if other.layer == layer { 0.5 * (other.gap + gap) } else { 0.9 };
					if other.point.distance_squared(point) < keep * keep {
						return true;
					}
				}
			}
		}
		false
	}

	fn add(&mut self, point: Vec2, gap: f32, layer: Layer) {
		self.cells.entry(Self::key(point)).or_default().push(Placed { point, gap, layer });
	}
}

pub fn plant(input: &PlantingInput) -> FloraPlanting {
	let library = input.library;
	let specs: Vec<_> = library.models.iter().map(|model| model.spec).collect();
	let mut rng = FloraRng::new(input.seed as u64 ^ 0x2026_1217);
	let mut planting = FloraPlanting::default();
	let mut neighbours = Neighbours::default();
	let half = 0.5 * PLANTING_SIZE;
	for kind in KINDS {
		let models: Vec<usize> = models_of(&specs, kind.kind)
			.into_iter()
			.filter(|&index| kind.names.is_empty() || kind.names.contains(&specs[index].name))
			.collect();
		if models.is_empty() {
			continue;
		}
		let density = if kind.kind == PlantKind::Palm { input.density.sqrt() } else { input.density };
		let tries = (PLANTING_SIZE * PLANTING_SIZE / (kind.gap * kind.gap) * kind.tries) as usize;
		for _ in 0..tries {
			let point = Vec2::new(rng.range(-half, half), rng.range(-half, half));
			let roll = rng.unit();
			if input.island.shore_distance(point) < 4.0 {
				continue;
			}
			let here = site(input.island, point);
			if here.height < 0.45 || here.slope > 0.55 {
				continue;
			}
			if roll > (kind.likes)(&here) * density {
				continue;
			}
			if !clear_of_rocks(input.rocks, point, 0.6) || neighbours.crowded(point, kind.gap, kind.layer) {
				continue;
			}
			let plant = place(input, kind, &models, &here, &mut rng);
			planting.plants.push(plant);
			neighbours.add(point, kind.gap, kind.layer);
		}
	}
	planting.plants.extend(super::grass::plant_grass(input, &planting.plants));
	planting.trunks = super::colliders::trunk_capsules(library, &planting.plants);
	planting
}

fn place(input: &PlantingInput, kind: &Kind, models: &[usize], here: &Site, rng: &mut FloraRng) -> PlantInstance {
	let library = input.library;
	let u = rng.unit();
	// Most of middle size, a few small and a few tall (swash).
	let scale = kind.scale[0] + (kind.scale[1] - kind.scale[0]) * (0.5 + 0.5 * (u - 0.5).signum() * (2.0 * u - 1.0).abs().powf(1.6));
	let yaw = rng.range(0.0, std::f32::consts::TAU);
	let seed = hash_unit((here.point.x * 73.0) as i32 as u32 ^ ((here.point.y * 151.0) as i32 as u32).rotate_left(13));
	let mut model = models[rng.below(models.len())];
	let mut rotation = Quat::from_rotation_y(yaw);
	if let Some([edge_lean, inside_lean]) = kind.lean {
		// Towards the water: down the distance to the shore.
		let step = 1.5;
		let island = input.island;
		let gradient = Vec2::new(
			island.shore_distance(here.point + Vec2::X * step) - island.shore_distance(here.point - Vec2::X * step),
			island.shore_distance(here.point + Vec2::Y * step) - island.shore_distance(here.point - Vec2::Y * step),
		);
		let towards = (-gradient.y).atan2(-gradient.x) + rng.range(-0.45, 0.45);
		let edge = 1.0 - ((here.wood + 2.0) / 8.0).clamp(0.0, 1.0);
		let lean = (inside_lean + (edge_lean - inside_lean) * edge) * (0.45 + 0.55 * rng.unit());
		// The variant whose trunk is built with the nearest lean, the rest as a tilt of the foot.
		model = *models
			.iter()
			.min_by(|a, b| {
				let distance = |index: &usize| (library.models[*index].spec.built_lean() - lean).abs();
				distance(a).total_cmp(&distance(b))
			})
			.unwrap();
		let residual = lean - library.models[model].spec.built_lean();
		let direction = Vec3::new(towards.cos(), 0.0, towards.sin());
		let tilt = Quat::from_axis_angle(Vec3::Y.cross(direction).normalize(), residual);
		// Local +X (the built lean) turned to face the water.
		rotation = tilt * Quat::from_rotation_y(-towards);
	}
	let sink = if kind.layer == Layer::Ground { 0.03 } else { 0.1 } * scale;
	PlantInstance {
		model: model as u32,
		position: Vec3::new(here.point.x, here.height - sink, here.point.y),
		rotation,
		scale,
		seed,
	}
}
