// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Engine.ts

//! The rigid body world. Rapier solves stone against stone and finds contacts; gravity, sand,
//! water, the carrying arm and the player's push are integrated here, because sand and water
//! only exist as samples from the GPU.
//!
//! - `mod.rs`: bodies in and out of the solver, loosening, carrying,
//! - `step.rs`: time, the integration of all forces but contact with other bodies,
//! - `contacts.rs`: what Rapier reports about bodies that meet,
//! - `sleep.rs`: bodies at rest, and whether the ground still holds them,
//! - `probes.rs`: the questions to and answers from the GPU,
//! - `litter.rs`: light bodies of litter taken from the ground (slots reused and retired).

mod contacts;
mod litter; // ---- Ground cover ----
mod probes;
mod sleep;
mod step;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod water_tests;

use std::collections::HashMap;

use glam::{DQuat, DVec3};
use rapier3d::dynamics::{MassProperties, RigidBodyBuilder};
use rapier3d::geometry::{ColliderBuilder, ColliderHandle, InteractionGroups, SharedShape, TriMeshFlags};
use rapier3d::prelude::ActiveEvents;
use rapier3d::math::{Matrix, Vector};
use rapier3d::pipeline::PhysicsWorld;

use super::carry::Carry;
use super::events::PhysicsEvents;
use super::ground::GroundMap;
use super::groups;
use super::lookup::Lookup;
use super::rapier_glue::{pose, to_vector};
use super::rigid::{Rigid, Surface};
use super::visitor::{Touchable, Visitor};
use contacts::ContactCollector;
pub use litter::LightBody;

/// Length of one solver step in seconds.
pub const STEP: f64 = 1.0 / 120.0;
/// Below this speed (m/s, also of the skin when turning) a body counts as calm.
const CALM_SPEED: f64 = 0.004;
const CALM_TIME: f64 = 0.4;
/// Radius in metres up to which a thrown stone tumbles at 0.5 rad/s per m/s; bigger ones turn as
/// slowly at their rim.
const TUMBLE_RADIUS: f64 = 0.12;

/// A body to put into the world.
pub struct RigidDesc {
	pub shape: super::hull::BodyShape,
	/// Centre of mass and attitude in the world.
	pub position: DVec3,
	pub rotation: DQuat,
	pub mass: f64,
	pub fixed: bool,
	/// Exact surface of a fixed body relative to its centre of mass, instead of the convex hull.
	pub surface: Option<Surface>,
	/// A fixed body that god mode may set loose, see `Engine::loosen`.
	pub loosens: bool,
}

pub struct Engine {
	pub bodies: Vec<Rigid>,
	pub events: PhysicsEvents,
	pub carry: Carry,
	pub map: GroundMap,
	pub lookup: Lookup,
	pub world: PhysicsWorld,
	pub visitor: Visitor,
	/// Wind at ten metres in m/s (x, z), pointing where it blows to. Near the ground it is weaker
	/// and comes in gusts.
	pub wind: (f64, f64),
	/// Seconds of simulated time, the same clock the probes are stamped with.
	pub time: f64,
	/// Smoothed age of answers when they arrive, seconds.
	latency: f64,
	/// Bodies that were simulated in the last step.
	pub awake: usize,
	spare: f64,
	frame: f64,
	/// Side of the simulated square, metres; nothing may leave it.
	domain: f64,
	owners: HashMap<ColliderHandle, usize>,
	/// Velocities handed to Rapier in the current step, linear then angular, per body.
	given: Vec<[f64; 6]>,
	/// Velocities of the current body before the step.
	start: [f64; 6],
	collector: ContactCollector,
	/// Bodies with answers that `understand` has not looked at yet.
	fresh: Vec<usize>,
	serial: i64,
}

impl Engine {
	pub fn new(domain: f64) -> Self {
		let mut world = PhysicsWorld::new();
		world.gravity = Vector::ZERO;
		world.integration_parameters.dt = STEP as f32;
		// Typical size of things in metres; scales Rapier's tolerances.
		world.integration_parameters.length_unit = 0.25;
		let visitor = Visitor::new(&mut world);
		Self {
			bodies: Vec::new(),
			events: PhysicsEvents::default(),
			carry: Carry::new(),
			map: GroundMap::new(domain),
			lookup: Lookup::new(domain),
			world,
			visitor,
			wind: (0.0, 0.0),
			time: 0.0,
			latency: 0.04,
			awake: 0,
			spare: 0.0,
			frame: 1.0 / 60.0,
			domain,
			owners: HashMap::new(),
			given: Vec::new(),
			start: [0.0; 6],
			collector: ContactCollector::default(),
			fresh: Vec::new(),
			serial: 0,
		}
	}

	pub fn add(&mut self, d: RigidDesc) -> usize {
		let id = self.bodies.len();
		let mut b = Rigid::new(id, d.shape, d.mass, d.fixed, !d.fixed);
		b.p = d.position;
		b.q = d.rotation;
		b.turn();
		b.p0 = b.p;
		b.q0 = b.q;
		b.home = (b.p, b.q);
		b.surface = if d.fixed { d.surface } else { None };
		b.loosens = d.fixed && d.loosens;
		// Answers to questions asked for an earlier body of this number are not about this one.
		b.placed = self.time;
		build(&mut self.world, &mut self.owners, &mut b);
		if !b.fixed && self.map.known() {
			b.patch.guess(&self.map, b.p.x, b.p.z, b.shape.radius + 0.06, self.time);
		}
		self.bodies.push(b);
		self.given.push([0.0; 6]);
		id
	}

	/// Every body leaves the solver; the world is empty again.
	pub fn clear(&mut self) {
		self.carry.release();
		for b in &self.bodies {
			self.world.remove_body(b.body);
		}
		self.bodies.clear();
		self.given.clear();
		self.owners.clear();
		self.fresh.clear();
		self.events.begin();
	}

	/// Takes the solver's body of `b` out, to build it anew.
	fn unbuild(&mut self, id: usize) {
		if self.carry.body == Some(id) {
			self.carry.release();
		}
		let b = &self.bodies[id];
		self.owners.remove(&b.collider);
		self.world.remove_body(b.body);
	}

	fn rebuild(&mut self, id: usize) {
		build(&mut self.world, &mut self.owners, &mut self.bodies[id]);
	}

	/// God mode takes a fixed stone of the scene (`Rigid::loosens`): from now on it is a loose body
	/// where it stands, at rest, with its convex hull, like any stone the hands can take. False for
	/// a body that cannot be set loose.
	pub fn loosen(&mut self, id: usize) -> bool {
		let b = &self.bodies[id];
		if !b.fixed || !b.loosens || !b.enabled {
			return false;
		}
		self.unbuild(id);
		let b = &mut self.bodies[id];
		b.fixed = false;
		b.grabbable = true;
		b.v = DVec3::ZERO;
		b.w = DVec3::ZERO;
		b.p0 = b.p;
		b.q0 = b.q;
		b.forget();
		b.airborne = 0.0;
		b.patch.time = -1.0;
		self.rebuild(id);
		if self.map.known() {
			let b = &mut self.bodies[id];
			b.patch.guess(&self.map, b.p.x, b.p.z, b.shape.radius + 0.06, self.time);
		}
		self.wake(id);
		true
	}

	pub fn body_of(&self, collider: ColliderHandle) -> Option<usize> {
		self.owners.get(&collider).copied()
	}

	/// Light stones are kicked aside by the player, heavy ones block the way.
	fn group_of(b: &Rigid) -> InteractionGroups {
		if b.fixed {
			groups::FIXED_BODY
		} else if b.debris {
			groups::DEBRIS_BODY
		} else if b.mass < groups::LIGHT_MASS {
			groups::LIGHT_BODY
		} else {
			groups::HEAVY_BODY
		}
	}

	fn set_groups(&mut self, id: usize, groups: InteractionGroups) {
		if let Some(collider) = self.world.colliders.get_mut(self.bodies[id].collider) {
			collider.set_collision_groups(groups);
		}
	}

	/// Puts a body somewhere else, at rest.
	pub fn place(&mut self, id: usize, position: DVec3, rotation: DQuat) {
		let time = self.time;
		let b = &mut self.bodies[id];
		b.enabled = true;
		b.p = position;
		b.q = rotation;
		b.turn();
		b.p0 = b.p;
		b.q0 = b.q;
		b.v = DVec3::ZERO;
		b.w = DVec3::ZERO;
		b.forget();
		b.submerged = 0.0;
		b.airborne = 1.0;
		b.dry = 1.0;
		b.soaked = 0.0;
		b.drenched = 0.0;
		b.patch.time = -1.0;
		b.placed = time;
		if self.map.known() {
			b.patch.guess(&self.map, b.p.x, b.p.z, b.shape.radius + 0.06, time);
		}
		self.sync(id);
		self.wake(id);
	}

	fn sync(&mut self, id: usize) {
		let b = &self.bodies[id];
		if let Some(body) = self.world.bodies.get_mut(b.body) {
			body.set_enabled(true);
			body.set_translation(to_vector(b.p), false);
			body.set_rotation(super::rapier_glue::to_rotation(b.q), false);
			body.set_linvel(to_vector(b.v), false);
			body.set_angvel(to_vector(b.w), false);
		}
	}

	pub fn wake(&mut self, id: usize) {
		let b = &mut self.bodies[id];
		if b.fixed {
			return;
		}
		b.asleep = false;
		b.calm = 0.0;
		if let Some(body) = self.world.bodies.get_mut(b.body) {
			body.wake_up(true);
		}
	}

	// ---- Carrying ----

	pub fn grab(&mut self, id: usize, point: DVec3, limit: f64) -> bool {
		let b = &self.bodies[id];
		if b.fixed || !b.enabled || !b.grabbable || b.mass > limit {
			return false;
		}
		if self.carry.body.is_some() {
			self.let_go(None);
		}
		self.carry.take(&self.bodies[id], point);
		self.set_groups(id, groups::HELD_BODY);
		self.bodies[id].rest_known = false;
		self.wake(id);
		true
	}

	pub fn let_go(&mut self, velocity: Option<DVec3>) -> Option<usize> {
		let id = self.carry.release()?;
		let b = &mut self.bodies[id];
		b.thrown = 0.5;
		if let Some(velocity) = velocity {
			b.v = velocity;
			// Thrown things tumble forwards; a big one no faster at its rim than a stone of a hand's
			// width: the hand turns a boulder over slowly, it does not twirl it like a pebble.
			let s = 0.5 * (TUMBLE_RADIUS / b.shape.mean_radius).min(1.0);
			b.w.x += velocity.z * s;
			b.w.z -= velocity.x * s;
			b.push = [0.0; 6];
			b.push_last = [0.0; 6];
		}
		self.wake(id);
		Some(id)
	}

	/// Moves the player's capsule, see `Visitor::move_capsule`.
	pub fn move_visitor(&mut self, from: DVec3, displacement: DVec3, radius: f64, height: f64, dt: f64) -> DVec3 {
		let touch = Touchable { owners: &self.owners, bodies: &mut self.bodies };
		self.visitor.move_capsule(&mut self.world, touch, from, displacement, radius, height, dt)
	}
}

/// The solver's body and collider of `b` as it is now: fixed with its exact surface, or loose with
/// its convex hull, or with its capsules (sticks and branches, `capsule_shape`).
fn build(world: &mut PhysicsWorld, owners: &mut HashMap<ColliderHandle, usize>, b: &mut Rigid) {
	let builder = if b.fixed {
		RigidBodyBuilder::fixed()
	} else {
		let k = (b.mass / b.shape.volume) as f32;
		let i = b.shape.inertia;
		let inertia = Matrix::from_cols(
			Vector::new(i.x_axis.x as f32, i.x_axis.y as f32, i.x_axis.z as f32) * k,
			Vector::new(i.y_axis.x as f32, i.y_axis.y as f32, i.y_axis.z as f32) * k,
			Vector::new(i.z_axis.x as f32, i.z_axis.y as f32, i.z_axis.z as f32) * k,
		);
		RigidBodyBuilder::dynamic()
			.can_sleep(false)
			.ccd_enabled(true)
			.additional_mass_properties(MassProperties::with_inertia_matrix(Vector::ZERO, b.mass as f32, inertia))
	};
	b.body = world.insert_body(builder.pose(pose(b.p, b.q)));
	let shape = &b.shape;
	let points: Vec<Vector> = shape.vertices.iter().map(|v| to_vector(*v)).collect();
	let collider = match (&b.surface, b.fixed) {
		(Some(surface), true) => {
			let vertices = surface.vertices.iter().map(|v| to_vector(*v)).collect();
			ColliderBuilder::trimesh_with_flags(vertices, surface.indices.clone(), TriMeshFlags::FIX_INTERNAL_EDGES).ok()
		}
		(_, false) if !shape.capsules.is_empty() => {
			let parts = shape
				.capsules
				.iter()
				.map(|part| (pose(DVec3::ZERO, DQuat::IDENTITY), SharedShape::capsule(to_vector(part.from), to_vector(part.to), part.radius as f32)))
				.collect();
			Some(ColliderBuilder::compound(parts))
		}
		_ => None,
	};
	let collider = collider
		.or_else(|| ColliderBuilder::convex_mesh(points.clone(), &shape.indices))
		.or_else(|| ColliderBuilder::convex_hull(&points))
		.expect("physics: degenerate shape");
	let mut collider = collider
		.density(0.0)
		.friction(b.material.on_rock as f32)
		.restitution(b.material.bounce as f32)
		.collision_groups(Engine::group_of(b));
	if !b.fixed {
		collider = collider.active_events(ActiveEvents::COLLISION_EVENTS);
	}
	b.collider = world.insert_collider(collider, Some(b.body));
	owners.insert(b.collider, b.id);
}
