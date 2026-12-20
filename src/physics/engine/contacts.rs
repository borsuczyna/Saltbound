// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Engine.ts (collide, speedAt)

//! What Rapier reports about bodies that meet: the number of partners of every body, which
//! decides how the velocities are handed over, and the knock of an impact.

use std::sync::Mutex;

use glam::DVec3;
use rapier3d::dynamics::RigidBodySet;
use rapier3d::geometry::{ColliderHandle, ColliderSet, CollisionEvent, ContactPair};
use rapier3d::math::Real;
use rapier3d::pipeline::EventHandler;
use rapier3d::prelude::{SoftBodySet, SoftBodyTearEvent};

use super::Engine;
use crate::physics::rapier_glue::from_vector;

/// Collision events of one step, in the order Rapier found them.
#[derive(Default)]
pub struct ContactCollector {
	events: Mutex<Vec<(ColliderHandle, ColliderHandle, bool)>>,
}

impl ContactCollector {
	fn drain(&self) -> Vec<(ColliderHandle, ColliderHandle, bool)> {
		std::mem::take(&mut *self.events.lock().unwrap())
	}
}

impl EventHandler for ContactCollector {
	fn handle_collision_event(&self, _bodies: &RigidBodySet, _colliders: &ColliderSet, event: CollisionEvent, _pair: Option<&ContactPair>) {
		let entry = match event {
			CollisionEvent::Started(a, b, _) => (a, b, true),
			CollisionEvent::Stopped(a, b, _) => (a, b, false),
		};
		self.events.lock().unwrap().push(entry);
	}

	fn handle_contact_force_event(&self, _dt: Real, _bodies: &RigidBodySet, _colliders: &ColliderSet, _pair: &ContactPair, _force: Real) {}

	fn handle_soft_body_tear_event(&self, _soft_bodies: &SoftBodySet, _event: &SoftBodyTearEvent) {}
}

impl Engine {
	/// Steps Rapier and works through what met and what parted.
	pub(super) fn step_world(&mut self) -> Vec<(ColliderHandle, ColliderHandle, bool)> {
		self.world.step_with_events(&(), &self.collector);
		self.collector.drain()
	}

	pub(super) fn collide(&mut self, h1: ColliderHandle, h2: ColliderHandle, started: bool, now: f64) {
		let a = self.owners.get(&h1).copied();
		let b = self.owners.get(&h2).copied();
		for id in [a, b].into_iter().flatten() {
			let body = &mut self.bodies[id];
			body.pairs = if started { body.pairs + 1 } else { (body.pairs - 1).max(0) };
		}
		let (Some(a), Some(b)) = (a, b) else { return };
		if !started {
			return;
		}
		let mut normal = DVec3::ZERO;
		let mut point = DVec3::ZERO;
		let mut points = 0;
		if let (Some(pair), Some(collider)) = (self.world.contact_pair(h1, h2), self.world.colliders.get(h1)) {
			let frame = *collider.position();
			for manifold in pair.manifolds() {
				normal = from_vector(manifold.data.normal);
				for contact in &manifold.points {
					point += from_vector(frame.transform_point(contact.local_p1));
					points += 1;
				}
			}
		}
		let (ra, rb) = (&self.bodies[a], &self.bodies[b]);
		let at = if points > 0 { point / points as f64 } else { (ra.p + rb.p) / 2.0 };
		let speed = (self.speed_at(a, at, normal) - self.speed_at(b, at, normal)).abs();
		let heavy = if ra.fixed {
			b
		} else if rb.fixed {
			a
		} else if ra.mass * ra.speed().powi(2) > rb.mass * rb.speed().powi(2) {
			a
		} else {
			b
		};
		let other = if heavy == a { b } else { a };
		let inverse = |id: usize| if self.bodies[id].fixed { 0.0 } else { 1.0 / self.bodies[id].mass };
		let reduced = 1.0 / (inverse(a) + inverse(b));
		let other_mass = self.bodies[other].mass;
		self.events.hit_solid(&mut self.bodies[heavy], other_mass, now, speed, at, reduced);
	}

	/// Speed of a surface point along n before contacts were solved.
	fn speed_at(&self, id: usize, at: DVec3, n: DVec3) -> f64 {
		let b = &self.bodies[id];
		if b.fixed || b.asleep {
			return 0.0;
		}
		let g = &self.given[id];
		let r = at - b.p0;
		let linear = DVec3::new(g[0], g[1], g[2]);
		let angular = DVec3::new(g[3], g[4], g[5]);
		(linear + angular.cross(r)).dot(n)
	}
}
