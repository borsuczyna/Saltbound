//! Litter in the hands and in the air: a piece the player picks up becomes a light rigid body in the
//! rock solver (a convex hull of its mesh, its own mass and a light material), which can be carried,
//! thrown, floats and drifts on the water like any loose body (`physics::water_forces`). Only a few
//! bodies are alive at a time; when more are taken, the one that has rested longest is frozen where it
//! lies and drawn from then on as a loose piece without a body (up to `MAX_LOOSE`).

use std::collections::VecDeque;

use glam::{DQuat, DVec3, Quat, Vec3};

use super::litter_kinds::{mass_of, LitterKind};
use super::litter_mesh::LitterMeshes;
use super::pick::LitterPick;
use crate::physics::engine::{Engine, RigidDesc};
use crate::physics::hull::hull;
use crate::physics::rigid::{Material, LITTER_NUT, LITTER_WOOD};

/// Pieces drawn from the CPU list at most (bodies and frozen ones); mirrors GROUND_DYNAMIC_ITEMS.
pub const MAX_LOOSE: usize = 256;
/// Lightest body the solver is given, kg: a single leaflet would be lighter.
const LIGHTEST: f32 = 0.03;
/// Seconds at rest after which a body may be frozen.
const SETTLED: f32 = 2.0;

/// A piece lying somewhere without a body.
#[derive(Clone, Copy)]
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
	/// The three vec4 of `GroundParams.dynamicItems`.
	pub fn packed(&self) -> [f32; 12] {
		let p = self.position;
		let q = self.rotation;
		[p.x, p.y, p.z, self.scale, q.x, q.y, q.z, q.w, self.kind as u32 as f32, self.variant as f32, self.wetness, 0.0]
	}
}

struct LitterBody {
	slot: usize,
	kind: LitterKind,
	variant: u32,
	scale: f32,
	/// Centre of mass relative to the mesh origin, in mesh axes.
	com: DVec3,
	still: f32,
}

pub struct LitterBodies {
	meshes: LitterMeshes,
	bodies: Vec<LitterBody>,
	/// Engine slots of retired bodies, for reuse.
	free: Vec<usize>,
	loose: VecDeque<LoosePiece>,
}

impl LitterBodies {
	pub fn new() -> Self {
		Self { meshes: LitterMeshes::build(), bodies: Vec::new(), free: Vec::new(), loose: VecDeque::new() }
	}

	/// The solver was emptied (a new rock field): every body is gone, frozen pieces as well.
	pub fn clear(&mut self) {
		self.bodies.clear();
		self.free.clear();
		self.loose.clear();
	}

	/// Turns a picked item into a body where it lay. Returns its engine slot.
	pub fn spawn(&mut self, engine: &mut Engine, pick: &LitterPick, max_bodies: usize) -> Option<usize> {
		let points = self.meshes.collision_points(pick.kind, pick.variant);
		let shape = hull(&points, pick.scale as f64)?;
		while self.bodies.len() >= max_bodies.max(1) {
			if !self.freeze_one(engine) {
				break;
			}
		}
		let com = shape.com;
		let rotation = DQuat::from_xyzw(pick.rotation.x as f64, pick.rotation.y as f64, pick.rotation.z as f64, pick.rotation.w as f64);
		let position = pick.position.as_dvec3() + rotation * com;
		let mass = mass_of(pick.kind, pick.scale).max(LIGHTEST) as f64;
		let desc = RigidDesc { shape, position, rotation, mass, fixed: false, surface: None, loosens: false };
		let slot = engine.put_light(self.free.pop(), desc, material_of(pick.kind));
		self.bodies.push(LitterBody { slot, kind: pick.kind, variant: pick.variant, scale: pick.scale, com, still: 0.0 });
		Some(slot)
	}

	/// Watches the bodies after the physics step: how long each has rested.
	pub fn update(&mut self, engine: &Engine, dt: f32) {
		let _scope = crate::profile!("litter_bodies");
		for body in &mut self.bodies {
			let b = &engine.bodies[body.slot];
			let resting = b.v.length() < 0.03 && b.w.length() < 0.2 && engine.carry.body != Some(body.slot);
			body.still = if resting { body.still + dt } else { 0.0 };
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
		let body = self.bodies.remove(index);
		let piece = Self::piece_of(&body, engine);
		engine.retire(body.slot);
		self.free.push(body.slot);
		if self.loose.len() >= MAX_LOOSE.saturating_sub(self.bodies.len() + 1) {
			self.loose.pop_front();
		}
		self.loose.push_back(piece);
		true
	}

	fn piece_of(body: &LitterBody, engine: &Engine) -> LoosePiece {
		let b = &engine.bodies[body.slot];
		let origin = b.p - b.q * body.com;
		LoosePiece {
			kind: body.kind,
			variant: body.variant,
			scale: body.scale,
			position: origin.as_vec3(),
			rotation: Quat::from_xyzw(b.q.x as f32, b.q.y as f32, b.q.z as f32, b.q.w as f32),
			wetness: b.soaked.clamp(0.0, 1.0) as f32,
		}
	}

	/// Every piece the renderer draws from the CPU: the bodies, then the frozen pieces.
	pub fn pieces(&self, engine: &Engine) -> Vec<[f32; 12]> {
		self.bodies
			.iter()
			.filter(|body| body.slot < engine.bodies.len() && engine.bodies[body.slot].enabled)
			.map(|body| Self::piece_of(body, engine).packed())
			.chain(self.loose.iter().map(LoosePiece::packed))
			.take(MAX_LOOSE)
			.collect()
	}
}

fn material_of(kind: LitterKind) -> &'static Material {
	match kind {
		LitterKind::Coconut | LitterKind::Husk => &LITTER_NUT,
		_ => &LITTER_WOOD,
	}
}
