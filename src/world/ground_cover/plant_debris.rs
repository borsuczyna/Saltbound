//! Plants that fell apart: a shrub or grass tussock dug out near the camera
//! (`world::flora::broken`) is no longer drawn by the flora renderer; here it becomes its pieces, a
//! light body for every stem of a shrub with its leaves (`LitterKind::Sprig`, the plant's own
//! geometry) or for each of a few clumps of a tussock's blades (`LitterKind::Tuft`). They start
//! where the plant stood, are nudged apart (outwards from the foot and towards the hole), fall into
//! the hole, tumble, come to rest on the sand and drift with the water. Pieces of plants pass through
//! each other (`groups::DEBRIS_BODY`), so the stems of one shrub, which start entangled, never push
//! each other apart.
//!
//! At most `MAX_BODIES` pieces move at a time; beyond that the one that rested longest is frozen
//! where it lies and drawn as a loose piece (`MAX_LOOSE` of them, the oldest go first).

use std::f32::consts::TAU;

use glam::{DVec3, Quat, Vec2, Vec3};

use super::litter_bodies::{LitterBodies, LoosePiece};
use super::litter_kinds::{LitterKind, TUFT_VARIANTS};
use super::litter_shapes::LitterShapes;
use super::plant_pieces::TUFTS_PER_TUSSOCK;
use crate::physics::engine::Engine;
use crate::world::flora::broken::BrokenPlant;
use crate::world::flora::species::{catalogue, PlantKind};

/// Pieces of plants that are bodies at a time.
const MAX_BODIES: usize = 96;
/// Pieces of plants that lie frozen at most.
const MAX_LOOSE: usize = 320;
/// The nudge that takes a plant apart: away from the foot, towards the hole (m/s), and the turn
/// that tips each piece outwards (rad/s).
const SPREAD_SPEED: f32 = 0.35;
const HOLE_SPEED: f32 = 0.2;
const TIP_RATE: f32 = 1.6;
/// Tufts stand this far from the foot of their tussock (m at scale 1).
const TUFT_RING: f32 = 0.07;

pub struct PlantDebris {
	bodies: LitterBodies,
	/// Kind of every model of the flora catalogue, by model index.
	kinds: Vec<PlantKind>,
}

impl PlantDebris {
	pub fn new() -> Self {
		Self { bodies: LitterBodies::new(MAX_LOOSE, true), kinds: catalogue().iter().map(|spec| spec.kind).collect() }
	}

	/// The solver was emptied: every piece is gone.
	pub fn clear(&mut self) {
		self.bodies.clear();
	}

	/// The plant falls apart into its pieces.
	pub fn break_apart(&mut self, engine: &mut Engine, shapes: &mut LitterShapes, plant: &BrokenPlant) {
		let pieces = match self.kinds.get(plant.model as usize) {
			Some(PlantKind::Shrub) => sprigs_of(shapes, plant),
			Some(PlantKind::Grass) => tufts_of(plant),
			_ => Vec::new(),
		};
		for piece in pieces {
			let Some(slot) = self.bodies.spawn(engine, shapes, &piece, MAX_BODIES) else { continue };
			nudge(engine, slot, plant);
		}
	}

	/// After the physics step.
	pub fn update(&mut self, engine: &Engine, dt: f32) {
		self.bodies.update(engine, dt);
	}

	/// Every piece the renderer draws from the CPU.
	pub fn pieces(&self, engine: &Engine, out: &mut Vec<LoosePiece>) {
		self.bodies.pieces(engine, out);
	}
}

/// Every stem of the shrub with its leaves, in the pose of the plant (the sprigs are in model space).
fn sprigs_of(shapes: &LitterShapes, plant: &BrokenPlant) -> Vec<LoosePiece> {
	let Some(variants) = shapes.meshes.plants.sprigs_of(plant.model) else { return Vec::new() };
	variants
		.map(|variant| LoosePiece {
			kind: LitterKind::Sprig,
			variant,
			scale: plant.scale,
			position: plant.foot,
			rotation: plant.rotation,
			wetness: 0.0,
		})
		.collect()
}

/// A few clumps of blades round the foot of the tussock, each turned its own way.
fn tufts_of(plant: &BrokenPlant) -> Vec<LoosePiece> {
	let first = (plant.seed * 7919.0) as u32;
	(0..TUFTS_PER_TUSSOCK)
		.map(|index| {
			let angle = TAU * (plant.seed + index as f32 / TUFTS_PER_TUSSOCK as f32);
			let offset = Vec3::new(angle.cos(), 0.0, angle.sin()) * (TUFT_RING * plant.scale);
			LoosePiece {
				kind: LitterKind::Tuft,
				variant: (first + index as u32) % TUFT_VARIANTS,
				scale: plant.scale,
				position: plant.foot + offset,
				rotation: Quat::from_rotation_y(-angle) * plant.rotation,
				wetness: 0.0,
			}
		})
		.collect()
}

/// Sets a new piece moving: outwards from the foot and towards the hole, tipping outwards.
fn nudge(engine: &mut Engine, slot: usize, plant: &BrokenPlant) {
	let b = &mut engine.bodies[slot];
	let out = Vec2::new(b.p.x as f32 - plant.foot.x, b.p.z as f32 - plant.foot.z).normalize_or(plant.towards);
	let push = out * SPREAD_SPEED + plant.towards * HOLE_SPEED;
	b.v += DVec3::new(push.x as f64, 0.0, push.y as f64);
	// Tips over about the horizontal axis across its way out.
	b.w += DVec3::new(out.y as f64, 0.0, -out.x as f64) * TIP_RATE as f64;
}
