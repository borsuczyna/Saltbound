//! Light pieces of litter in the solver: a dry frond, a branch or a coconut that the hands took from
//! the ground, the branches lying near the player, the pieces of a plant that fell apart
//! (src/world/ground_cover). They are ordinary loose bodies with a light material; their slots are
//! reused and taken out of the world again, since the ground cover keeps only so many bodies alive.

use glam::DVec3;

use super::{build, Engine, RigidDesc};
use crate::physics::rigid::{Material, Rigid};

/// How a light body enters the solver.
#[derive(Clone, Copy)]
pub struct LightBody {
	pub material: &'static Material,
	/// A piece of a plant that fell apart (passes through other light litter).
	pub debris: bool,
	/// Lies where it is put and sleeps until something touches it or its ground goes (a branch
	/// taken over from the scatter), instead of being simulated from the start.
	pub resting: bool,
}

impl Engine {
	/// Puts a loose body into slot `id`, or into a new slot when `id` is None. Whatever lay in that
	/// slot before leaves the solver. Returns the slot.
	pub fn put_light(&mut self, id: Option<usize>, d: RigidDesc, light: LightBody) -> usize {
		let id = match id {
			Some(id) if id < self.bodies.len() => {
				self.retire(id);
				id
			}
			_ => {
				let id = self.add(d);
				self.unbuild(id);
				let b = &mut self.bodies[id];
				b.material = light.material;
				b.debris = light.debris;
				self.rebuild(id);
				self.settle_light(id, light.resting);
				return id;
			}
		};
		let mut b = Rigid::new(id, d.shape, d.mass, false, true);
		b.material = light.material;
		b.debris = light.debris;
		b.p = d.position;
		b.q = d.rotation;
		b.turn();
		b.p0 = b.p;
		b.q0 = b.q;
		b.home = (b.p, b.q);
		b.placed = self.time;
		build(&mut self.world, &mut self.owners, &mut b);
		if self.map.known() {
			b.patch.guess(&self.map, b.p.x, b.p.z, b.shape.radius + 0.06, self.time);
		}
		self.bodies[id] = b;
		self.given[id] = [0.0; 6];
		self.settle_light(id, light.resting);
		id
	}

	/// A new light body starts moving, or (`resting`) lies asleep where it was put: it learns how the
	/// sand sits under it from the first answers and wakes when touched, undermined or washed.
	fn settle_light(&mut self, id: usize, resting: bool) {
		if !resting {
			self.wake(id);
			return;
		}
		let now = self.time;
		let b = &mut self.bodies[id];
		b.asleep = true;
		b.rest_known = false;
		b.rest_since = now;
		b.v = DVec3::ZERO;
		b.w = DVec3::ZERO;
		if let Some(body) = self.world.bodies.get_mut(b.body) {
			body.sleep();
		}
	}

	/// Takes the body of slot `id` out of the solver; the slot stays, disabled, until it is reused.
	pub fn retire(&mut self, id: usize) {
		if id >= self.bodies.len() || !self.bodies[id].enabled {
			return;
		}
		self.unbuild(id);
		let b = &mut self.bodies[id];
		b.enabled = false;
		b.v = DVec3::ZERO;
		b.w = DVec3::ZERO;
	}
}
