// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Engine.ts (update, step, integrate, handOver, breeze, applyShove, keepInside, absorb, sane, rescue)

//! Time: whole solver steps of 1/120 s, the remainder bridged by interpolation. Every step
//! integrates gravity, water, air, the arm and the player's push here, with short sub-steps near
//! the sand; Rapier then adds what bodies do to each other.

use glam::{DQuat, DVec3};

use super::{Engine, CALM_SPEED, CALM_TIME, STEP};
use crate::physics::math::{clamp, mix, spin, spin_between};
use crate::physics::rapier_glue::{from_rotation, from_vector, to_vector};
use crate::physics::rigid::Rigid;
use crate::physics::sand_contact::solve_sand;
use crate::physics::water_forces::{feel_air, feel_water, WATER_DENSITY};
use crate::physics::GRAVITY;

const MAX_STEPS: usize = 8;
/// Wind at the height of a stone compared with ten metres above it.
const NEAR_GROUND: f64 = 0.55;

impl Engine {
	/// Nothing beyond this is left alone: farther out, bodies are drawn back.
	fn soft_edge(&self) -> f64 {
		self.domain / 2.0 - 5.0
	}

	/// Bodies never get beyond this.
	fn hard_edge(&self) -> f64 {
		self.domain / 2.0 - 0.6
	}

	/// Advances by whole sub-steps; the remainder is bridged by interpolation, see `blend`.
	pub fn update(&mut self, dt: f64) {
		let _scope = crate::profile!("physics");
		self.events.begin();
		self.frame = mix(self.frame, dt, 0.1);
		self.spare += dt;
		let mut n = (self.spare / STEP + 1e-6).floor() as usize;
		if n > MAX_STEPS {
			n = MAX_STEPS;
			self.spare = n as f64 * STEP;
		}
		self.spare = (self.spare - n as f64 * STEP).max(0.0);
		let end = self.time + dt;
		self.carry.begin_frame(dt);
		for i in 0..n {
			let _step = crate::profile!("physics_step");
			self.visitor.advance(&mut self.world, (i + 1) as f64 / n as f64);
			let left = (n - 1 - i) as f64 * STEP;
			self.step(end - left - self.spare, left);
		}
		if n > 0 {
			self.visitor.end_frame(&mut self.world);
		}
		self.time = end;
		if n > 0 {
			for id in 0..self.bodies.len() {
				self.after_frame(id, dt);
			}
		}
	}

	/// Settledness, sanity of sleepers and the water a body carries, once per frame.
	fn after_frame(&mut self, id: usize, dt: f64) {
		let held = self.carry.body == Some(id);
		let b = &mut self.bodies[id];
		if !b.enabled || b.fixed {
			return;
		}
		// Slow changes only: a wall that comes and goes would make waves of its own.
		let lies = b.asleep
			|| (!held && (b.airborne < 0.05 || b.pairs > 0) && !b.afloat && b.speed() < if b.settled { 0.6 } else { 0.3 });
		b.unsettled = if lies == b.settled { 0.0 } else { b.unsettled + dt };
		if b.unsettled > if lies { 0.12 } else { 0.03 } {
			b.settled = lies;
			b.unsettled = 0.0;
		}
		// Sleepers are not stepped; whatever damaged one must not reach the renderer.
		if b.asleep {
			if !sane(b) {
				self.rescue(id);
			}
			return;
		}
		let part = b.submerged / b.shape.volume;
		if part > 0.15 {
			self.events.stir(b, dt);
		}
		if part > b.drenched {
			b.drenched = part;
			b.owed = 0.0;
		} else if b.drenched > 0.0 && part < 0.02 {
			if b.dry > 8.0 {
				b.drenched = 0.0;
			} else if b.contacts == 0 && !held {
				self.events.drip(b, dt);
			}
		}
	}

	/// How far rendering is between the last two steps, 0..1.
	pub fn blend(&self) -> f64 {
		clamp(self.spare / STEP, 0.0, 1.0)
	}

	fn step(&mut self, now: f64, left: f64) {
		let integrate = crate::profile!("integrate");
		self.awake = 0;
		for id in 0..self.bodies.len() {
			let b = &mut self.bodies[id];
			if b.fixed || !b.enabled {
				continue;
			}
			if b.asleep {
				// Rapier wakes bodies that get hit.
				let sleeping = self.world.bodies.get(b.body).map_or(true, |body| body.is_sleeping());
				if sleeping {
					b.p0 = b.p;
					b.q0 = b.q;
					continue;
				}
				self.wake(id);
			}
			self.awake += 1;
			self.integrate(id, now, left);
		}
		drop(integrate);
		let rapier = crate::profile!("rapier");
		let met = self.step_world();
		drop(rapier);
		let contacts = crate::profile!("contacts");
		for id in 0..self.bodies.len() {
			let b = &self.bodies[id];
			if !b.fixed && b.enabled && !b.asleep {
				self.absorb(id, now);
			}
		}
		for (a, b, started) in met {
			self.collide(a, b, started, now);
		}
		drop(contacts);
		for id in 0..self.bodies.len() {
			let b = &self.bodies[id];
			if b.calm > CALM_TIME && !b.asleep && b.enabled {
				self.try_sleep(id, now);
			}
		}
	}

	/// All forces except contact with other bodies; leaves the mean velocity of the step with Rapier.
	fn integrate(&mut self, id: usize, now: f64, left: f64) {
		let dt = STEP;
		let held = self.carry.body == Some(id);
		let (soft_edge, hard_edge) = (self.soft_edge(), self.hard_edge());
		let wind = self.wind;
		let b = &mut self.bodies[id];
		b.p0 = b.p;
		b.q0 = b.q;
		self.start = [b.v.x, b.v.y, b.v.z, b.w.x, b.w.y, b.w.z];
		if !b.patch.known() {
			// Nothing is known about the ground here yet: wait in place.
			b.v = DVec3::ZERO;
			b.w = DVec3::ZERO;
			self.given[id] = [0.0; 6];
			if let Some(body) = self.world.bodies.get_mut(b.body) {
				body.set_linvel(to_vector(DVec3::ZERO), true);
				body.set_angvel(to_vector(DVec3::ZERO), true);
			}
			return;
		}
		// Faster than its own samples: fall back to the coarse map.
		if (b.p.x - b.patch.cx).hypot(b.p.z - b.patch.cz) > b.shape.radius + 0.35 && self.map.known() {
			b.patch.guess(&self.map, b.p.x, b.p.z, b.shape.radius + 0.06, now);
		}

		// Water
		let before = b.submerged;
		feel_water(b, now);
		let part = b.submerged / b.shape.volume;
		if part > 0.05 {
			if b.dry > 0.1 && b.v.y < -0.2 {
				let plunge = -b.v.y + 0.3 * b.v.x.hypot(b.v.z);
				self.events.enter_water(b, now, plunge);
			}
			b.dry = 0.0;
			b.soaked += dt;
		} else {
			if part < 0.02 && b.soaked > 0.25 && b.dry == 0.0 && b.v.y > 0.3 {
				self.events.leave_water(b, b.v.y);
			}
			b.dry += dt;
			if b.dry > 0.1 {
				b.soaked = 0.0;
			}
		}
		if b.submerged > before {
			// Water that has to get out of the way takes part of the momentum.
			let share = WATER_DENSITY * (b.submerged - before);
			let k = share / (b.mass + 0.5 * WATER_DENSITY * before + share);
			let water = DVec3::new(b.patch.flow_x, b.patch.water_rise, b.patch.flow_z);
			b.v += (water - b.v) * k;
		}

		let total = b.mass + b.virtual_mass;
		let im = 1.0 / total;
		let soft = 1.0 / (1.0 + b.drag_rate * dt);
		let soft_turn = 1.0 / (1.0 + b.spin_rate * dt);
		let mut force = b.lift + b.drag * soft - DVec3::Y * (b.mass * GRAVITY);
		let mut torque = b.lift_torque + b.drag_torque * soft_turn;
		if part > 0.0 {
			b.w *= 1.0 / (1.0 + 1.2 * part * dt);
		}

		let mut slipped = false;
		let mut regroup = false;
		if held {
			slipped = !self.carry.pull(b, dt, left, &mut force, &mut torque);
		} else if b.thrown > 0.0 {
			b.thrown -= dt;
			regroup = b.thrown <= 0.0;
		}
		if b.shove.time > 0.0 {
			apply_shove(b, total, &mut force, &mut torque);
		}
		keep_inside(b, total, &mut force, soft_edge, hard_edge);

		// Short steps near the sand, so that fast bodies feel every centimetre of it.
		let mean = b.shape.mean_radius;
		let speed = b.v.length() + b.spin_speed() * mean;
		let near = b.p.y + b.lowest() - b.patch.top < 0.04 + 1.5 * speed * dt;
		let n = if near { clamp((speed * dt / (0.12 * mean + 0.005)).ceil(), 1.0, 8.0) as usize } else { 1 };
		let h = dt / n as f64;
		let push = b.push;
		let push_linear = DVec3::new(push[0], push[1], push[2]);
		let push_angular = DVec3::new(push[3], push[4], push[5]);
		if !near {
			b.contacts = 0;
			b.load = 0.0;
		}
		let air = breeze(wind, b.p.x, b.p.z, now);
		for _ in 0..n {
			feel_air(b, air, h);
			b.v += force * im * h + push_linear / n as f64;
			b.w += b.inverse * torque * h + push_angular / n as f64;
			if near {
				solve_sand(b, im, h, if n > 2 { 5 } else { 8 });
				if b.contacts > 0 {
					if b.airborne > 0.06 {
						let approach = b.approach;
						self.events.hit_sand(b, now, approach);
					}
					b.airborne = 0.0;
				} else {
					b.airborne += h;
				}
			} else {
				b.airborne += h;
			}
			b.p += b.v * h;
			b.q = spin(b.q, b.w, h);
			b.turn();
		}
		b.afloat = part > 0.01 && b.contacts == 0;
		if b.pairs > 0 {
			// Rolling friction between stones, which Rapier does not know.
			let turning = b.spin_speed();
			let trace = b.inverse.x_axis.x + b.inverse.y_axis.y + b.inverse.z_axis.z;
			let loss = b.material.rolling * mean * b.mass * push_linear.length() * trace / 3.0;
			let keep = if turning > 1e-9 { (1.0 - loss / turning).max(0.0) } else { 1.0 };
			b.w *= keep;
		}

		// Rapier gets the mean velocity, minus what it is expected to add itself.
		let turn_rate = if n == 1 { b.w } else { spin_between(b.q0, b.q, dt) };
		let linear = (b.p - b.p0) / dt - push_linear;
		let angular = turn_rate - push_angular;
		self.given[id] = [linear.x, linear.y, linear.z, angular.x, angular.y, angular.z];
		self.hand_over(id);

		if slipped {
			self.let_go(None);
		}
		if regroup {
			let groups = Engine::group_of(&self.bodies[id]);
			self.set_groups(id, groups);
		}
	}

	/// Tells Rapier the velocity the body would reach without touching others. In contact the
	/// change has to arrive as a force, spread over Rapier's own sub-steps like gravity: its warm
	/// starting relies on that, and piles only stand with it.
	fn hand_over(&mut self, id: usize) {
		let (given, start) = (self.given[id], self.start);
		let b = &mut self.bodies[id];
		let Some(body) = self.world.bodies.get_mut(b.body) else { return };
		let d = DVec3::new(given[0] - start[0], given[1] - start[1], given[2] - start[2]);
		let smooth = b.pairs > 0 && d.x.abs() + d.y.abs() + d.z.abs() < 1.0;
		if b.forced {
			body.reset_forces(false);
			body.reset_torques(false);
			b.forced = false;
		}
		let s = if smooth { start } else { given };
		body.set_linvel(to_vector(DVec3::new(s[0], s[1], s[2])), true);
		body.set_angvel(to_vector(DVec3::new(s[3], s[4], s[5])), true);
		if !smooth {
			return;
		}
		body.add_force(to_vector(d * (b.mass / STEP)), true);
		let a = DVec3::new(given[3] - start[3], given[4] - start[4], given[5] - start[5]) / STEP;
		body.add_torque(to_vector(b.inertia() * a), true);
		b.forced = true;
	}

	/// Reads back what contacts with other bodies did.
	fn absorb(&mut self, id: usize, now: f64) {
		let given = self.given[id];
		let held = self.carry.body == Some(id);
		let b = &mut self.bodies[id];
		let Some(body) = self.world.bodies.get(b.body) else { return };
		b.p = from_vector(body.translation());
		b.q = from_rotation(body.rotation());
		b.turn();
		if b.pairs > 0 {
			let linear = from_vector(body.linvel());
			let angular = from_vector(body.angvel());
			let delta = [
				linear.x - given[0],
				linear.y - given[1],
				linear.z - given[2],
				angular.x - given[3],
				angular.y - given[4],
				angular.z - given[5],
			];
			for (k, d) in delta.into_iter().enumerate() {
				if k < 3 {
					b.v[k] += d - b.push[k];
				} else {
					b.w[k - 3] += d - b.push[k];
				}
				// Steady loads repeat from step to step, impacts do not: only the repeating part is anticipated.
				let last = b.push_last[k];
				b.push[k] = if d * last > 0.0 {
					if d.abs() < last.abs() {
						d
					} else {
						last
					}
				} else {
					0.0
				};
				b.push_last[k] = d;
			}
			b.touching = true;
		} else if b.touching {
			b.v -= DVec3::new(b.push[0], b.push[1], b.push[2]);
			b.w -= DVec3::new(b.push[3], b.push[4], b.push[5]);
			b.push = [0.0; 6];
			b.push_last = [0.0; 6];
			b.touching = false;
		}

		if !sane(b) {
			self.rescue(id);
			return;
		}
		let size = b.shape.mean_radius;
		let still = b.v.abs().element_sum() < CALM_SPEED && b.w.abs().element_sum() * size < CALM_SPEED;
		if still && (b.contacts > 0 || b.pairs > 0) && !held && b.shove.time <= 0.0 {
			if b.calm == 0.0 {
				b.rest_since = now;
			}
			b.calm += STEP;
		} else {
			b.calm = 0.0;
		}
		if b.rest_known && (b.p - b.rest_pose).length() > 0.004 {
			b.rest_known = false;
		}
		if b.calm > 0.3 {
			b.home = (b.p, b.q);
		}
	}

	fn rescue(&mut self, id: usize) {
		eprintln!("physics: body {id} was lost, put back");
		if self.carry.body == Some(id) {
			self.let_go(None);
		}
		let hard = self.hard_edge();
		let (position, rotation): (DVec3, DQuat) = self.bodies[id].home;
		let position = DVec3::new(clamp(position.x, -hard, hard), position.y + 0.05, clamp(position.z, -hard, hard));
		self.place(id, position, rotation);
	}
}

/// Positions and speeds a body can really have; anything else is a numerical accident.
fn sane(b: &Rigid) -> bool {
	let (p, q, v, w) = (b.p, b.q, b.v, b.w);
	p.x.abs() < 1e3
		&& p.z.abs() < 1e3
		&& p.y > -30.0
		&& p.y < 200.0
		&& v.abs().element_sum() < 400.0
		&& (q.x + q.y + q.z + q.w + w.x + w.y + w.z).is_finite()
}

/// Wind at knee height, with gusts that travel along.
fn breeze(wind: (f64, f64), x: f64, z: f64, now: f64) -> DVec3 {
	let speed = wind.0.hypot(wind.1);
	if speed < 0.05 {
		return DVec3::ZERO;
	}
	let t = now - (x * wind.0 + z * wind.1) / (speed * speed.max(2.0));
	let gust = NEAR_GROUND * (1.0 + 0.24 * (0.83 * t + 0.3).sin() + 0.16 * (2.17 * t + 1.7).sin() + 0.1 * (4.9 * t + 0.6).sin());
	let veer = 0.18 * (0.53 * t).sin() + 0.09 * (1.7 * t + 2.0).sin();
	DVec3::new(gust * (wind.0 - wind.1 * veer), 0.0, gust * (wind.1 + wind.0 * veer))
}

fn apply_shove(b: &mut Rigid, total: f64, force: &mut DVec3, torque: &mut DVec3) {
	b.shove.time -= STEP;
	let s = b.shove;
	let l = s.x.hypot(s.z);
	if l < 1e-4 {
		return;
	}
	let (dx, dz) = (s.x / l, s.z / l);
	let r = s.at - b.p;
	let (v, w) = (b.v, b.w);
	let speed = (v.x + w.y * r.z - w.z * r.y) * dx + (v.z + w.x * r.y - w.y * r.x) * dz;
	let f = clamp((l - speed) * total * 0.25 / STEP, 0.0, s.force);
	let (fx, fz) = (f * dx, f * dz);
	force.x += fx;
	force.z += fz;
	torque.x += r.y * fz;
	torque.y += r.z * fx - r.x * fz;
	torque.z -= r.y * fx;
}

/// Nothing may leave the simulated square: floating things are nudged back, the rest is stopped.
fn keep_inside(b: &mut Rigid, total: f64, force: &mut DVec3, soft: f64, hard: f64) {
	for k in [0, 2] {
		let a = b.p[k];
		let out = a.abs() - soft;
		if out <= 0.0 {
			continue;
		}
		let side = a.signum();
		let drawn = if b.submerged > 0.0 || b.contacts == 0 { 1.0 } else { 0.0 };
		force[k] -= side * total * (0.45 * out).min(1.6) * drawn;
		if a.abs() > hard {
			b.p[k] = side * hard;
			if b.v[k] * side > 0.0 {
				b.v[k] = 0.0;
			}
		}
	}
}
