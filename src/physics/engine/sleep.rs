// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Engine.ts (trySleep, learnRest, checkSleeper)

//! Bodies at rest are not stepped. A sleeper remembers how the sand sat under it and wakes when
//! the ground it stands on is washed away or the water pulls harder than the sand holds.

use glam::DVec3;

use super::{Engine, CALM_TIME};
use crate::physics::math::clamp;
use crate::physics::rapier_glue::to_vector;
use crate::physics::water_forces::feel_water;
use crate::physics::GRAVITY;

impl Engine {
	/// A body may sleep once everything it touches is calm too.
	pub(super) fn try_sleep(&mut self, id: usize, now: f64) {
		let b = &self.bodies[id];
		if b.pairs > 0 {
			for pair in self.world.contact_pairs_with(b.collider) {
				let other = if pair.collider1 == b.collider { pair.collider2 } else { pair.collider1 };
				let ready = self.owners.get(&other).is_some_and(|&o| {
					let o = &self.bodies[o];
					o.fixed || o.asleep || o.calm >= 0.5 * CALM_TIME
				});
				if !ready {
					return;
				}
			}
		}
		if !b.patch.known() {
			return;
		}
		let b = &mut self.bodies[id];
		b.asleep = true;
		b.v = DVec3::ZERO;
		b.w = DVec3::ZERO;
		b.p0 = b.p;
		b.q0 = b.q;
		b.push = [0.0; 6];
		b.push_last = [0.0; 6];
		if !b.rest_known {
			b.rest_since = now;
		}
		if let Some(body) = self.world.bodies.get_mut(b.body) {
			if b.forced {
				body.reset_forces(false);
				body.reset_torques(false);
				b.forced = false;
			}
			body.set_linvel(to_vector(DVec3::ZERO), false);
			body.set_angvel(to_vector(DVec3::ZERO), false);
			body.sleep();
		}
	}

	/// Remembers how the mapped sand sits under a resting body.
	pub(super) fn learn_rest(&mut self, id: usize) {
		let b = &mut self.bodies[id];
		let limit = 2.0 * (clamp(0.06 * b.shape.mean_radius, 0.004, 0.015) + 0.03);
		for i in 0..b.shape.contact.count() {
			let r = b.r * b.shape.contact.position[i];
			let gap = b.p.y + r.y - b.patch.at(b.p.x + r.x, b.p.z + r.z);
			// Points that hover over a hollow do not count as supported later on.
			b.rest[i] = if b.normal_force[i] > 0.0 || gap < limit { gap.max(0.0) } else { -1.0 };
		}
		b.rest_pose = b.p;
		b.rest_level = b.patch.free(b.p.x, b.p.z);
		b.rest_known = true;
	}

	/// New facts about the ground around a sleeping body: does it still rest safely?
	pub(super) fn check_sleeper(&mut self, id: usize) {
		let time = self.time;
		let b = &mut self.bodies[id];
		if !b.rest_known {
			if b.patch.time > b.rest_since + 0.04 {
				self.learn_rest(id);
			}
			return;
		}
		// A body laid down asleep (a branch taken over from the scatter) has never pressed on the sand:
		// every point that rested on it counts alike.
		let pressed = b.normal_force.iter().any(|&f| f > 0.0);
		let (mut lost, mut total) = (0.0, 0.0);
		for i in 0..b.shape.contact.count() {
			let f = if pressed { b.normal_force[i] } else if b.rest[i] >= 0.0 { 1.0 } else { 0.0 };
			if f <= 0.0 {
				continue;
			}
			total += f;
			let r = b.r * b.shape.contact.position[i];
			if b.p.y + r.y - b.patch.at(b.p.x + r.x, b.p.z + r.z) - b.rest[i] > 0.006 {
				lost += f;
			}
		}
		let support = total > 0.0 && lost > 0.2 * total;
		if support || b.rest_level - b.patch.free(b.p.x, b.p.z) > 0.012 + 0.06 * b.shape.mean_radius {
			// What was remembered is outdated; look again once the body has found its new rest.
			b.rest_known = false;
			self.wake(id);
			return;
		}
		if b.patch.wet > 0.02 {
			feel_water(b, time);
			let pull = (b.drag.x + b.lift.x).hypot(b.drag.z + b.lift.z);
			// Sand around the foot of an embedded stone helps friction to hold it.
			let grip = b.material.on_sand
				* (b.mass * GRAVITY - b.lift.y - b.drag.y).max(0.0)
				* (1.0 + 3.0 * b.sink.max(0.0) / b.shape.mean_radius).min(4.0);
			if pull > 0.5 * grip {
				self.wake(id);
			}
		} else {
			b.submerged = 0.0;
		}
	}
}
