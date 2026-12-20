// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Rigid.ts

//! State of one body as the solver sees it. Only stones exist on this beach, so the material
//! table of swash is reduced to granite.

use glam::{DMat3, DQuat, DVec3};
use rapier3d::dynamics::RigidBodyHandle;
use rapier3d::geometry::ColliderHandle;

use super::ground::GroundPatch;
use super::hull::BodyShape;

pub struct Material {
	/// kg per cubic metre.
	pub density: f64,
	/// Coulomb friction on sand and between bodies.
	pub on_sand: f64,
	pub on_rock: f64,
	/// Restitution against other bodies and, at best, on firm sand.
	pub bounce: f64,
	pub sand_bounce: f64,
	/// Rolling resistance as a lever arm relative to the radius.
	pub rolling: f64,
}

pub const ROCK: Material = Material { density: 2650.0, on_sand: 0.62, on_rock: 0.68, bounce: 0.12, sand_bounce: 0.0, rolling: 0.05 };

// ---- Ground cover ----
/// Dry wood and palm leaf litter: grippy, dull, rolls badly.
pub const LITTER_WOOD: Material = Material { density: 450.0, on_sand: 0.7, on_rock: 0.6, bounce: 0.2, sand_bounce: 0.02, rolling: 0.3 };
/// A coconut in its husk: springy and round.
pub const LITTER_NUT: Material = Material { density: 400.0, on_sand: 0.55, on_rock: 0.5, bounce: 0.35, sand_bounce: 0.04, rolling: 0.12 };
/// Green stems with their leaves, clumps of grass: they catch and hold, they do not bounce or roll.
pub const LITTER_LEAFY: Material = Material { density: 300.0, on_sand: 0.9, on_rock: 0.75, bounce: 0.05, sand_bounce: 0.0, rolling: 0.6 };

/// Exact surface of a fixed body relative to its centre of mass, metres.
#[derive(Clone)]
pub struct Surface {
	pub vertices: Vec<DVec3>,
	pub indices: Vec<[u32; 3]>,
}

/// Push by the visitor: wanted velocity, strongest force, where it acts, how long it lasts.
#[derive(Clone, Copy, Default)]
pub struct Shove {
	pub x: f64,
	pub z: f64,
	pub force: f64,
	pub at: DVec3,
	pub time: f64,
}

pub struct Rigid {
	pub id: usize,
	pub shape: BodyShape,
	pub material: &'static Material,
	/// kg.
	pub mass: f64,
	/// Never moves; a fixed body that `loosens` becomes loose in god mode (Engine::loosen).
	pub fixed: bool,
	pub grabbable: bool,
	pub loosens: bool,
	/// Exact surface of the fixed body, kept for when it is fastened again.
	pub surface: Option<Surface>,
	pub body: RigidBodyHandle,
	pub collider: ColliderHandle,
	pub enabled: bool,

	/// Centre of mass, attitude, velocities.
	pub p: DVec3,
	pub q: DQuat,
	pub v: DVec3,
	pub w: DVec3,
	/// Pose one step earlier, for interpolation.
	pub p0: DVec3,
	pub q0: DQuat,
	/// Last pose known to be sane.
	pub home: (DVec3, DQuat),
	/// Rotation matrix and inverse inertia in world axes, both follow q.
	pub r: DMat3,
	pub inverse: DMat3,
	inverse_local: DMat3,
	inertia_local: DMat3,

	/// Velocity change (linear, angular) that contacts with other bodies are expected to cause in the coming step.
	pub push: [f64; 6],
	pub push_last: [f64; 6],
	pub touching: bool,
	/// Contacts with other bodies, counted by Rapier's events.
	pub pairs: i32,
	/// True while Rapier holds a force for this body.
	pub forced: bool,

	pub patch: GroundPatch,
	/// Priority bookkeeping of the probes.
	pub asked: i64,
	/// Answers up to this time belong to an earlier place.
	pub placed: f64,

	// Sand contact: forces of the last step per contact point, for warm starting.
	pub normal_force: Vec<f64>,
	pub friction_force: Vec<DVec3>,
	pub roll_torque: DVec3,
	/// Total normal force in newtons and number of points in contact.
	pub load: f64,
	pub contacts: usize,
	/// Deepest point below the free sand surface.
	pub sink: f64,
	/// Approach speed into the sand at the start of the last solve.
	pub approach: f64,
	/// Seconds since the body last stood on sand.
	pub airborne: f64,
	/// Remembered gaps between contact points and the mapped sand while the body rests.
	pub rest: Vec<f64>,
	pub rest_since: f64,
	pub rest_known: bool,
	pub rest_pose: DVec3,
	pub rest_level: f64,

	// Water
	pub submerged: f64,
	pub wetness: f64,
	pub lift: DVec3,
	pub lift_torque: DVec3,
	pub drag: DVec3,
	pub drag_torque: DVec3,
	pub drag_rate: f64,
	pub spin_rate: f64,
	pub virtual_mass: f64,
	pub afloat: bool,
	/// Seconds out of the water, and seconds in it since it was dry.
	pub dry: f64,
	pub soaked: f64,
	/// Water clinging to a body that came out of the sea, 0..1, and drops it still has to shed.
	pub drenched: f64,
	pub owed: f64,

	/// Lies on the ground and blocks the water, instead of floating, falling or being carried.
	pub settled: bool,
	/// Seconds since the opposite of `settled` became true.
	pub unsettled: f64,

	// Sleep
	pub asleep: bool,
	pub calm: f64,

	pub shove: Shove,
	/// Seconds left in which a released body ignores the person who threw it.
	pub thrown: f64,
	/// A piece of a plant that fell apart: it passes through other light litter (groups::DEBRIS_BODY).
	pub debris: bool,
	/// Time of the last sound per kind of event.
	pub sounded: [f64; 4],
}

impl Rigid {
	pub fn new(id: usize, shape: BodyShape, mass: f64, fixed: bool, grabbable: bool) -> Self {
		let contacts = shape.contact.count();
		let density = mass / shape.volume;
		let inertia_local = shape.inertia * density;
		let mut rigid = Self {
			id,
			material: &ROCK,
			mass,
			fixed,
			grabbable,
			loosens: false,
			surface: None,
			body: RigidBodyHandle::invalid(),
			collider: ColliderHandle::invalid(),
			enabled: true,
			p: DVec3::ZERO,
			q: DQuat::IDENTITY,
			v: DVec3::ZERO,
			w: DVec3::ZERO,
			p0: DVec3::ZERO,
			q0: DQuat::IDENTITY,
			home: (DVec3::ZERO, DQuat::IDENTITY),
			r: DMat3::IDENTITY,
			inverse: inertia_local.inverse(),
			inverse_local: inertia_local.inverse(),
			inertia_local,
			push: [0.0; 6],
			push_last: [0.0; 6],
			touching: false,
			pairs: 0,
			forced: false,
			patch: GroundPatch::default(),
			asked: -1000,
			placed: -1.0,
			normal_force: vec![0.0; contacts],
			friction_force: vec![DVec3::ZERO; contacts],
			roll_torque: DVec3::ZERO,
			load: 0.0,
			contacts: 0,
			sink: 0.0,
			approach: 0.0,
			airborne: 1.0,
			rest: vec![0.0; contacts],
			rest_since: 0.0,
			rest_known: false,
			rest_pose: DVec3::ZERO,
			rest_level: 0.0,
			submerged: 0.0,
			wetness: 0.0,
			lift: DVec3::ZERO,
			lift_torque: DVec3::ZERO,
			drag: DVec3::ZERO,
			drag_torque: DVec3::ZERO,
			drag_rate: 0.0,
			spin_rate: 0.0,
			virtual_mass: 0.0,
			afloat: false,
			dry: 1.0,
			soaked: 0.0,
			drenched: 0.0,
			owed: 0.0,
			settled: false,
			unsettled: 0.0,
			asleep: false,
			calm: 0.0,
			shove: Shove::default(),
			thrown: 0.0,
			debris: false,
			sounded: [-1.0; 4],
			shape,
		};
		rigid.turn();
		rigid
	}

	/// Inertia tensor in world axes.
	pub fn inertia(&self) -> DMat3 {
		self.r * self.inertia_local * self.r.transpose()
	}

	/// Call after every change of q.
	pub fn turn(&mut self) {
		self.r = DMat3::from_quat(self.q);
		self.inverse = self.r * self.inverse_local * self.r.transpose();
	}

	pub fn speed(&self) -> f64 {
		self.v.length()
	}

	pub fn spin_speed(&self) -> f64 {
		self.w.length()
	}

	/// Horizontal reach of the body in a direction, from its centre.
	pub fn reach(&self, dx: f64, dz: f64) -> f64 {
		let local = self.r.transpose() * DVec3::new(dx, 0.0, dz);
		self.shape.vertices.iter().map(|v| v.dot(local)).fold(0.0, f64::max)
	}

	/// Height of the lowest point relative to the centre.
	pub fn lowest(&self) -> f64 {
		let down = self.r.row(1);
		self.shape.vertices.iter().map(|v| v.dot(down)).fold(0.0, f64::min)
	}

	pub fn forget(&mut self) {
		self.normal_force.fill(0.0);
		self.friction_force.fill(DVec3::ZERO);
		self.roll_torque = DVec3::ZERO;
		self.push = [0.0; 6];
		self.push_last = [0.0; 6];
		self.rest_known = false;
		self.calm = 0.0;
	}
}
