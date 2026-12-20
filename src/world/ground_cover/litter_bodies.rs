//! Litter in the hands and in the air: a piece the player picks up, a stiff piece whose ground was
//! dug away, or a piece of a plant that fell apart becomes a light rigid body in the rock solver
//! (its shape and mass from `litter_shapes`, a light material), which can be carried, thrown, floats
//! and drifts on the water like any loose body (`physics::water_forces`). Only so many bodies are
//! alive at a time; when more are made, the one that has rested longest is frozen where it lies and
//! drawn from then on as a loose piece without a body (up to the pool's loose limit, the oldest go
//! first).

use std::collections::VecDeque;

use glam::{DQuat, DVec3, Quat, Vec3};

use super::litter_kinds::LitterKind;
use super::litter_shapes::LitterShapes;
use super::pick::LitterPick;
use crate::physics::engine::{Engine, LightBody, RigidDesc};
use crate::physics::rigid::{Material, LITTER_LEAFY, LITTER_NUT, LITTER_WOOD};

/// Seconds at rest after which a body may be frozen.
const SETTLED: f32 = 2.0;

/// A piece lying somewhere without a body, or the pose of a body as it is drawn.
#[derive(Clone, Copy, Debug)]
pub struct LoosePiece {
	pub kind: LitterKind,
	pub variant: u32,
	pub scale: f32,
	/// Origin of the mesh.
	pub position: Vec3,
	pub rotation: Quat,
	pub wetness: f32,
}

impl LoosePiece {
	/// The piece of the scatter that `pick` describes, where it lies.
	pub fn from_pick(pick: &LitterPick) -> Self {
		Self { kind: pick.kind, variant: pick.variant, scale: pick.scale, position: pick.position, rotation: pick.rotation, wetness: 0.0 }
	}

	/// The three vec4 of `GroundParams.dynamicItems`.
	pub fn packed(&self) -> [f32; 12] {
		let p = self.position;
		let q = self.rotation;
		[p.x, p.y, p.z, self.scale, q.x, q.y, q.z, q.w, self.kind as u32 as f32, self.variant as f32, self.wetness, 0.0]
	}

	/// Where the body of `slot` holds this piece now; `com` is its centre of mass in mesh axes.
	pub fn follow(&mut self, engine: &Engine, slot: usize, com: DVec3) {
		let b = &engine.bodies[slot];
		let origin = b.p - b.q * com;
		self.position = origin.as_vec3();
		self.rotation = Quat::from_xyzw(b.q.x as f32, b.q.y as f32, b.q.z as f32, b.q.w as f32);
		self.wetness = b.soaked.clamp(0.0, 1.0) as f32;
	}
}

/// The light body of a piece where it lies: its description for the solver and its centre of mass
/// in mesh axes. None for a mesh without a shape.
pub fn body_of(shapes: &mut LitterShapes, piece: &LoosePiece) -> Option<(RigidDesc, DVec3)> {
	let shape = shapes.shape(piece.kind, piece.variant, piece.scale)?;
	let com = shape.com;
	let q = piece.rotation;
	let rotation = DQuat::from_xyzw(q.x as f64, q.y as f64, q.z as f64, q.w as f64).normalize();
	let position = piece.position.as_dvec3() + rotation * com;
	let mass = shapes.mass(piece.kind, piece.variant, piece.scale) as f64;
	Some((RigidDesc { shape, position, rotation, mass, fixed: false, surface: None, loosens: false }, com))
}

pub fn material_of(kind: LitterKind) -> &'static Material {
	match kind {
		LitterKind::Coconut | LitterKind::Husk => &LITTER_NUT,
		LitterKind::Sprig | LitterKind::Tuft => &LITTER_LEAFY,
		_ => &LITTER_WOOD,
	}
}

struct LitterBody {
	slot: usize,
	piece: LoosePiece,
	/// Centre of mass relative to the mesh origin, in mesh axes.
	com: DVec3,
	still: f32,
}

pub struct LitterBodies {
	bodies: Vec<LitterBody>,
	/// Engine slots of retired bodies, for reuse.
	free: Vec<usize>,
	loose: VecDeque<LoosePiece>,
	/// Frozen pieces kept at most.
	loose_limit: usize,
	/// The bodies are pieces of plants (`groups::DEBRIS_BODY`).
	debris: bool,
}

impl LitterBodies {
	pub fn new(loose_limit: usize, debris: bool) -> Self {
		Self { bodies: Vec::new(), free: Vec::new(), loose: VecDeque::new(), loose_limit, debris }
	}

	/// The solver was emptied (a new rock field): every body is gone, frozen pieces as well.
	pub fn clear(&mut self) {
		self.bodies.clear();
		self.free.clear();
		self.loose.clear();
	}

	/// Turns a piece into a body where it lies, at rest; at most `max_bodies` live, the one that
	/// rested longest is frozen to make room. Returns its engine slot.
	pub fn spawn(&mut self, engine: &mut Engine, shapes: &mut LitterShapes, piece: &LoosePiece, max_bodies: usize) -> Option<usize> {
		let (desc, com) = body_of(shapes, piece)?;
		while self.bodies.len() >= max_bodies.max(1) {
			if !self.freeze_one(engine) {
				break;
			}
		}
		let light = LightBody { material: material_of(piece.kind), debris: self.debris, resting: false };
		let slot = engine.put_light(self.free.pop(), desc, light);
		self.bodies.push(LitterBody { slot, piece: *piece, com, still: 0.0 });
		Some(slot)
	}

	/// Watches the bodies after the physics step: how long each has rested.
	pub fn update(&mut self, engine: &Engine, dt: f32) {
		for body in &mut self.bodies {
			let b = &engine.bodies[body.slot];
			let resting = b.v.length() < 0.03 && b.w.length() < 0.2 && engine.carry.body != Some(body.slot);
			body.still = if resting { body.still + dt } else { 0.0 };
			if b.enabled {
				body.piece.follow(engine, body.slot, body.com);
			}
		}
	}

	/// Freezes the body that has rested longest, or else the oldest one not in the hands.
	fn freeze_one(&mut self, engine: &mut Engine) -> bool {
		let held = engine.carry.body;
		let candidate = self
			.bodies
			.iter()
			.enumerate()
			.filter(|(_, body)| Some(body.slot) != held)
			.max_by(|(i, a), (j, b)| {
				let a_rest = (a.still >= SETTLED, a.still, std::cmp::Reverse(*i));
				let b_rest = (b.still >= SETTLED, b.still, std::cmp::Reverse(*j));
				a_rest.partial_cmp(&b_rest).unwrap_or(std::cmp::Ordering::Equal)
			})
			.map(|(index, _)| index);
		let Some(index) = candidate else { return false };
		let mut body = self.bodies.remove(index);
		if engine.bodies[body.slot].enabled {
			body.piece.follow(engine, body.slot, body.com);
		}
		engine.retire(body.slot);
		self.free.push(body.slot);
		if self.loose.len() >= self.loose_limit {
			self.loose.pop_front();
		}
		self.loose.push_back(body.piece);
		true
	}

	/// Every piece the renderer draws from the CPU: the bodies, then the frozen pieces.
	pub fn pieces(&self, engine: &Engine, out: &mut Vec<LoosePiece>) {
		let alive = self.bodies.iter().filter(|body| body.slot < engine.bodies.len() && engine.bodies[body.slot].enabled);
		out.extend(alive.map(|body| body.piece));
		out.extend(self.loose.iter().copied());
	}
}
