// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Engine.ts (receive, learn, understand, ask, urgency, askBody)

//! The link to the GPU: every frame the bodies ask about the sand and water around and below
//! them, most urgent first; the answers arrive two or three frames later.

use std::cmp::Ordering;

use super::Engine;
use crate::physics::ground::{PATCH, RING};
use crate::physics::math::{clamp, mix};
use crate::physics::probe_port::{ProbeAnswers, ProbeQuestions, QUERY_STRIDE, SOLID_CELL};

impl Engine {
	/// Takes the answers that arrived. Answers often arrive two or three frames at once and only
	/// the newest counts: what follows from them is worked out once per body.
	pub fn receive(&mut self, answers: &[ProbeAnswers]) {
		self.fresh.clear();
		for a in answers {
			self.latency = mix(self.latency, clamp(self.time - a.time, 0.0, 0.15), 0.08);
			self.map.store(a);
			self.lookup.store_rays(a);
			let mut i = 0;
			while i < a.count {
				let tag = a.queries[i * QUERY_STRIDE + 3];
				let mut n = 1;
				while i + n < a.count && a.queries[(i + n) * QUERY_STRIDE + 3] == tag {
					n += 1;
				}
				if tag < 0.0 {
					self.lookup.store(a, i, n);
				} else {
					self.learn(tag as usize, a, i, n);
				}
				i += n;
			}
		}
		let fresh = std::mem::take(&mut self.fresh);
		for &id in &fresh {
			self.understand(id);
		}
		self.fresh = fresh;
	}

	fn learn(&mut self, id: usize, a: &ProbeAnswers, first: usize, count: usize) {
		let Some(b) = self.bodies.get_mut(id) else { return };
		// Answers to questions from before the body was moved by hand are worthless.
		if !b.enabled || a.time <= b.placed || count < RING {
			return;
		}
		if !b.patch.stale {
			self.fresh.push(id);
		}
		b.patch.store(a, first, count);
	}

	fn understand(&mut self, id: usize) {
		let b = &mut self.bodies[id];
		b.patch.derive();
		if b.asleep {
			self.check_sleeper(id);
		} else if !b.rest_known && b.calm > 0.2 && b.patch.time > b.rest_since + 0.04 {
			self.learn_rest(id);
		}
	}

	/// Writes the questions of this frame, most urgent first.
	pub fn ask(&mut self, port: &mut ProbeQuestions) {
		port.time = self.time;
		self.lookup.ask(port);
		let mut order: Vec<(usize, f64)> = Vec::new();
		let mut sleepers: usize = 0;
		for b in &self.bodies {
			if b.fixed || !b.enabled {
				continue;
			}
			if b.asleep {
				sleepers += 1;
			}
			order.push((b.id, self.urgency(b.id)));
		}
		// Longest waiting first; sleepers are content with an eighth of the attention.
		order.sort_by(|p, q| q.1.partial_cmp(&p.1).unwrap_or(Ordering::Equal));
		let mut resting = sleepers.div_ceil(8) as i64;
		for (id, _) in order {
			if port.room() < PATCH {
				break;
			}
			let b = &self.bodies[id];
			if b.asleep && b.rest_known {
				resting -= 1;
				if resting < 0 {
					continue;
				}
			}
			self.ask_body(id, port);
		}
		self.serial += 1;
	}

	fn urgency(&self, id: usize) -> f64 {
		let b = &self.bodies[id];
		let age = (self.serial - b.asked) as f64;
		let base = if self.carry.body == Some(id) {
			1e6
		} else if b.asleep && b.rest_known {
			0.0
		} else {
			1e3
		};
		base + age * (1.0 + b.speed())
	}

	fn ask_body(&mut self, id: usize, port: &mut ProbeQuestions) {
		let lead = if self.bodies[id].asleep { 0.0 } else { self.latency + 0.5 * self.frame };
		let b = &mut self.bodies[id];
		b.asked = self.serial;
		// Ask where the body will be when the answer is used.
		let cx = b.p.x + b.v.x * lead;
		let cz = b.p.z + b.v.z * lead;
		let margin = (1.25 * SOLID_CELL).max(0.05);
		let reach = (0.25 * b.shape.mean_radius).max(0.03);
		let tag = id as i32;
		for k in 0..RING {
			let (s, c) = (k as f64 / RING as f64 * std::f64::consts::TAU).sin_cos();
			let d = b.reach(c, s) + margin;
			port.point(cx + c * d, cz + s * d, reach, tag);
		}
		// The lowest surface points.
		let contact = &b.shape.contact;
		let want = (PATCH - RING).min(contact.count());
		let mut lowest: Vec<(f64, usize)> = (0..contact.count()).map(|i| ((b.r * contact.position[i]).y, i)).collect();
		lowest.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(Ordering::Equal));
		for &(_, i) in lowest.iter().take(want) {
			let r = b.r * contact.position[i];
			port.point(cx + r.x, cz + r.z, reach, tag);
		}
	}
}
