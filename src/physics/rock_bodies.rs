// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Physics.ts

//! The rock field of the island as bodies. Every rock instance becomes one body of the same
//! number: light stones loose with the convex hull of their surface, boulders fixed with their
//! exact surface (god mode sets them loose at the first grip, swash `loosens`). After each frame
//! the interpolated poses and motions go back into the instances, which the renderer and the
//! sand and water simulations read.

use glam::{DMat3, DQuat, DVec3, Quat, Vec3};
use rapier3d::geometry::{Ball, ColliderHandle, Ray};
use rapier3d::parry::query::ShapeCastOptions;
use rapier3d::pipeline::QueryFilter;

use super::carry::{DRAG_MASS, MAX_MASS};
use super::engine::{Engine, RigidDesc};
use super::ground::GroundSample;
use super::groups;
use super::hull::{hull, BodyShape};
use super::lookup::GroundKind;
use super::obstacles::{Capsule, StaticObstacles};
use super::probe_port::{ProbeAnswers, ProbeQuestions};
use super::rapier_glue::{from_vector, pose, to_vector};
use super::rigid::{Surface, ROCK};
use crate::world::rocks::collision_shape::CollisionShapes;
use crate::world::rocks::{RockInstance, RockMotion};

/// A body under the reticle.
#[derive(Clone, Copy, Debug)]
pub struct BodyHit {
	pub body: usize,
	pub point: DVec3,
	pub distance: f64,
	/// kg; infinite for a fixed stone the hands cannot take.
	pub mass: f64,
	pub radius: f64,
	pub grabbable: bool,
}

struct Link {
	/// Centre of mass in the frame of the instance, metres.
	com: DVec3,
	/// Seconds since the body last moved.
	still: f32,
	settled: bool,
	fixed: bool,
}

pub struct RockBodies {
	pub engine: Engine,
	shapes: CollisionShapes,
	links: Vec<Link>,
	/// Convex hulls already built, per archetype and scale.
	hulls: Vec<(usize, f32, BodyShape)>,
	/// Palm trunks and other fixed obstacles; they stay when the rock field is replaced.
	obstacles: StaticObstacles,
}

impl RockBodies {
	pub fn new(domain: f64) -> Self {
		Self {
			engine: Engine::new(domain),
			shapes: CollisionShapes::build(),
			links: Vec::new(),
			hulls: Vec::new(),
			obstacles: StaticObstacles::default(),
		}
	}

	/// Replaces the fixed obstacles that are not rocks (palm trunks).
	pub fn set_obstacles(&mut self, capsules: &[Capsule]) {
		self.obstacles.replace(&mut self.engine.world, capsules);
	}

	/// Puts the rocks of a new field into an empty world. Masses follow the hulls, as in swash
	/// (`Physics.rockMass`); whatever the hands cannot drag stands fixed.
	pub fn attach(&mut self, instances: &mut [RockInstance]) {
		self.engine.clear();
		self.links.clear();
		for rock in instances.iter_mut() {
			let shape = self.hull_of(rock.archetype, rock.scale);
			let mass = shape.volume * ROCK.density;
			let fixed = mass > DRAG_MASS;
			let q = rock.rotation;
			let rotation = DQuat::from_xyzw(q.x as f64, q.y as f64, q.z as f64, q.w as f64).normalize();
			let com = shape.com;
			let position = rock.center.as_dvec3() + DMat3::from_quat(rotation) * com;
			let scale = rock.scale as f64;
			let surface = fixed.then(|| {
				let exact = &self.shapes.surfaces[rock.archetype];
				Surface { vertices: exact.vertices.iter().map(|v| v.as_dvec3() * scale - com).collect(), indices: exact.indices.clone() }
			});
			self.engine.add(RigidDesc { shape, position, rotation, mass, fixed, surface, loosens: fixed });
			self.links.push(Link { com, still: 0.0, settled: false, fixed });
			rock.mass = mass as f32;
			rock.movable = !fixed;
			rock.motion = RockMotion { fixed, ..RockMotion::default() };
		}
	}

	fn hull_of(&mut self, archetype: usize, scale: f32) -> BodyShape {
		if let Some((_, _, shape)) = self.hulls.iter().find(|(a, s, _)| *a == archetype && (*s - scale).abs() < 1e-6) {
			return shape.clone();
		}
		let points: Vec<DVec3> = self.shapes.surfaces[archetype].vertices.iter().map(|v| v.as_dvec3()).collect();
		let shape = hull(&points, scale as f64).expect("physics: a rock without a convex hull");
		self.hulls.push((archetype, scale, shape.clone()));
		shape
	}

	/// God mode: the hands lift, carry and throw every body, however heavy. Turned off while they
	/// hold one that is now too heavy even to drag, they let it go.
	pub fn set_god(&mut self, on: bool) {
		let carry = &mut self.engine.carry;
		carry.god = on;
		if !on && carry.body.is_some_and(|id| self.engine.bodies[id].mass > DRAG_MASS) {
			self.engine.let_go(None);
		}
	}

	pub fn god(&self) -> bool {
		self.engine.carry.god
	}

	/// Heaviest body the hands take, kg; beyond MAX_MASS only to drag it, without god mode.
	fn limit(&self) -> f64 {
		if self.god() {
			f64::INFINITY
		} else {
			DRAG_MASS
		}
	}

	pub fn update(&mut self, dt: f64) {
		self.engine.update(dt);
	}

	pub fn receive(&mut self, answers: &[ProbeAnswers]) {
		self.engine.receive(answers);
	}

	pub fn ask(&mut self, questions: &mut ProbeQuestions) {
		self.engine.ask(questions);
	}

	/// Pose between the last two steps and motion of every body into its instance. Returns true
	/// when a body came to rest, left its rest or came loose: the static rock data must refresh.
	pub fn write(&mut self, instances: &mut [RockInstance], dt: f32) -> bool {
		let blend = self.engine.blend();
		let mut refresh = false;
		for ((rock, link), b) in instances.iter_mut().zip(&mut self.links).zip(&self.engine.bodies) {
			refresh |= b.fixed != link.fixed || b.settled != link.settled;
			link.fixed = b.fixed;
			link.settled = b.settled;
			let moving = !b.fixed && b.enabled && !b.asleep && b.calm == 0.0;
			link.still = if moving { 0.0 } else { link.still + dt };
			rock.motion = RockMotion {
				linear: if moving { b.v.as_vec3() } else { Vec3::ZERO },
				angular: if moving { b.w.as_vec3() } else { Vec3::ZERO },
				still_seconds: link.still,
				fixed: b.fixed,
			};
			rock.movable = !b.fixed;
			if b.fixed || !b.enabled {
				continue;
			}
			let p = b.p0.lerp(b.p, blend);
			let q0 = if b.q0.dot(b.q) < 0.0 { -b.q0 } else { b.q0 };
			let q = (q0 * (1.0 - blend) + b.q * blend).normalize();
			let center = p - DMat3::from_quat(q) * link.com;
			rock.center = center.as_vec3();
			rock.rotation = Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32);
		}
		refresh
	}

	// ---- What the hands do ----

	/// The body under the reticle. Pebbles are hard to hit: the reticle is as thick as a fingertip.
	pub fn pick_body(&mut self, origin: DVec3, direction: DVec3, max: f64) -> Option<BodyHit> {
		let flat = direction.x.hypot(direction.z);
		if flat > 1e-3 && self.engine.carry.body.is_none() {
			self.engine.carry.right = DVec3::new(-direction.z / flat, 0.0, direction.x / flat);
		}
		let filter = self.pick_filter();
		let world = &self.engine.world;
		let ray = Ray::new(to_vector(origin), to_vector(direction));
		let hit = world.cast_ray(&ray, max as f32, true, filter);
		let direct = hit.and_then(|(collider, t)| self.hit_of(collider, origin, direction, t as f64));
		if direct.is_some_and(|hit| hit.grabbable) {
			return direct;
		}
		let reach = direct.map_or(max, |hit| hit.distance);
		let r = 0.006 + 0.005 * max.min(reach);
		let ball = Ball::new(r.min(0.05) as f32);
		let options = ShapeCastOptions { max_time_of_impact: reach as f32, stop_at_penetration: false, ..ShapeCastOptions::default() };
		let near = world.cast_shape(&pose(origin, DQuat::IDENTITY), to_vector(direction), &ball, options, filter);
		if let Some((collider, cast)) = near {
			if Some(collider) != hit.map(|(c, _)| c) {
				if let Some(mut soft) = self.hit_of(collider, origin, direction, cast.time_of_impact as f64) {
					if soft.grabbable {
						soft.point = from_vector(cast.witness1);
						return Some(soft);
					}
				}
			}
		}
		direct
	}

	/// The first body along a thin ray, never the carried one.
	pub fn cast_body(&self, origin: DVec3, direction: DVec3, max: f64) -> Option<BodyHit> {
		let ray = Ray::new(to_vector(origin), to_vector(direction));
		let (collider, t) = self.engine.world.cast_ray(&ray, max as f32, true, self.pick_filter())?;
		self.hit_of(collider, origin, direction, t as f64)
	}

	fn pick_filter(&self) -> QueryFilter<'static> {
		let filter = QueryFilter::default().groups(groups::PICK_QUERY);
		match self.engine.carry.body {
			Some(id) => filter.exclude_rigid_body(self.engine.bodies[id].body),
			None => filter,
		}
	}

	fn hit_of(&self, collider: ColliderHandle, origin: DVec3, direction: DVec3, t: f64) -> Option<BodyHit> {
		let id = self.engine.body_of(collider)?;
		let b = &self.engine.bodies[id];
		let takes = self.takes(id);
		Some(BodyHit {
			body: id,
			point: origin + direction * t,
			distance: t,
			// A fixed stone of the scene weighs what it weighs to god mode, which takes it.
			mass: if b.fixed && !takes { f64::INFINITY } else { b.mass },
			radius: b.shape.mean_radius,
			// Up to MAX_MASS it is lifted and carried, beyond it only dragged or rolled.
			grabbable: takes || (!b.fixed && b.grabbable && b.mass <= self.limit()),
		})
	}

	/// The hit of the body `id` at its centre, as if the reticle rested on it (scripted presets).
	pub fn hit_at_centre(&self, id: usize, eye: DVec3) -> Option<BodyHit> {
		let b = self.engine.bodies.get(id)?;
		let takes = self.takes(id);
		Some(BodyHit {
			body: id,
			point: b.p,
			distance: (b.p - eye).length(),
			mass: b.mass,
			radius: b.shape.mean_radius,
			grabbable: takes || (!b.fixed && b.grabbable),
		})
	}

	/// kg of a body, also of one that stands fixed.
	pub fn mass_of(&self, id: usize) -> f64 {
		self.engine.bodies[id].mass
	}

	/// A fixed stone of the scene that god mode takes, setting it loose.
	fn takes(&self, id: usize) -> bool {
		let b = &self.engine.bodies[id];
		self.god() && b.fixed && b.loosens && b.enabled
	}

	/// The hands close on a body. A fixed stone that god mode takes comes loose where it stands.
	pub fn grab(&mut self, id: usize, point: DVec3) -> bool {
		if id >= self.engine.bodies.len() {
			return false;
		}
		if self.takes(id) && !self.engine.loosen(id) {
			return false;
		}
		let limit = self.limit();
		self.engine.grab(id, point, limit)
	}

	/// Where the grabbed point should be; angles count from the moment of grabbing.
	pub fn hold(&mut self, target: DVec3, yaw: f64, pitch: f64, press: f64) {
		self.engine.carry.aim(target, yaw, pitch, press);
	}

	/// Lets go, with `velocity` for a throw.
	pub fn release(&mut self, velocity: Option<DVec3>) {
		let Some(id) = self.engine.carry.body else { return };
		// A body that was only dragged keeps what it has; nobody throws it.
		if self.engine.bodies[id].mass > MAX_MASS && !self.god() {
			self.engine.let_go(None);
			return;
		}
		let velocity = velocity.filter(|v| v.is_finite());
		self.engine.let_go(velocity);
	}

	pub fn held(&self) -> Option<usize> {
		self.engine.carry.body
	}

	// ---- What the player and the hands know about the ground ----

	pub fn sample(&mut self, x: f64, z: f64) -> GroundSample {
		let engine = &mut self.engine;
		engine.lookup.sample(&engine.map, x, z, engine.time)
	}

	/// The sand the view meets first along a ray: on the bed where it looks into water.
	pub fn ground(&mut self, origin: DVec3, direction: DVec3, far: f64) -> Option<DVec3> {
		let engine = &mut self.engine;
		let hit = engine.lookup.ground(&engine.map, origin, direction, far, engine.time)?;
		Some(match hit.kind {
			GroundKind::Sand => hit.point,
			GroundKind::Water => {
				let sand = engine.lookup.sample(&engine.map, hit.point.x, hit.point.z, engine.time).sand;
				DVec3::new(hit.point.x, sand, hit.point.z)
			}
		})
	}

	/// `from` is the point between the feet. Vertical movement is blocked by rocks only, not by
	/// sand. Returns the free displacement and whether it ended on top of a rock.
	pub fn move_visitor(&mut self, from: DVec3, displacement: DVec3, radius: f64, height: f64, dt: f64) -> (DVec3, bool) {
		let moved = self.engine.move_visitor(from, displacement, radius, height, dt);
		(moved, self.engine.visitor.on_rock)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn rock(archetype: usize, center: Vec3, scale: f32) -> RockInstance {
		RockInstance {
			archetype,
			center,
			rotation: Quat::from_rotation_y(0.7),
			scale,
			radius: scale * 1.7,
			mass: 0.0,
			movable: false,
			colour_seed: 0.0,
			tint: 0.0,
			lichen: 0.0,
			footprint: [scale, scale],
			yaw: 0.7,
			embed_depth: 0.0,
			wetness_tile: 0,
			motion: RockMotion::default(),
		}
	}

	#[test]
	fn cobbles_are_loose_and_boulders_fixed() {
		let mut bodies = RockBodies::new(160.0);
		let mut instances = vec![rock(0, Vec3::new(2.0, 0.2, 0.0), 0.12), rock(1, Vec3::new(-4.0, 0.5, 1.0), 0.9)];
		bodies.attach(&mut instances);
		let (cobble, boulder) = (&instances[0], &instances[1]);
		assert!(cobble.movable && cobble.mass > 2.0 && cobble.mass < MAX_MASS as f32, "cobble {} kg", cobble.mass);
		assert!(!boulder.movable && boulder.mass > 1000.0, "boulder {} kg", boulder.mass);
		// Rapier finds new colliders after its first step.
		bodies.update(1.0 / 60.0);

		let eye = DVec3::new(2.0, 1.5, 1.5);
		let ray = (cobble.center.as_dvec3() - eye).normalize();
		let hit = bodies.pick_body(eye, ray, 4.0).expect("the reticle rests on the cobble");
		assert_eq!(hit.body, 0);
		assert!(hit.grabbable);
		assert!(bodies.grab(hit.body, hit.point));
		assert_eq!(bodies.held(), Some(0));

		let eye = DVec3::new(-4.0, 2.0, 4.0);
		let ray = (boulder.center.as_dvec3() - eye).normalize();
		let hit = bodies.pick_body(eye, ray, 8.0).expect("the reticle rests on the boulder");
		assert_eq!(hit.body, 1);
		assert!(!hit.grabbable);
	}
}
