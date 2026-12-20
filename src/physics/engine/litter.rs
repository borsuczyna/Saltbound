//! Light pieces of litter in the solver: a dry frond, a branch or a coconut that the hands took from
//! the ground (src/world/ground_cover/litter_bodies.rs). They are ordinary loose bodies with a light
//! material; their slots are reused and taken out of the world again, since the litter keeps only a
//! few bodies alive at a time.

use glam::DVec3;

use super::{build, Engine, RigidDesc};
use crate::physics::rigid::{Material, Rigid};

impl Engine {
	/// Puts a loose body of `material` into slot `id`, or into a new slot when `id` is None. Whatever
	/// lay in that slot before leaves the solver. Returns the slot.
	pub fn put_light(&mut self, id: Option<usize>, d: RigidDesc, material: &'static Material) -> usize {
		let id = match id {
			Some(id) if id < self.bodies.len() => {
				self.retire(id);
				id
			}
			_ => {
				let id = self.add(d);
				self.unbuild(id);
				let b = &mut self.bodies[id];
				b.material = material;
				self.rebuild(id);
				return id;
			}
		};
		let mut b = Rigid::new(id, d.shape, d.mass, false, true);
		b.material = material;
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
		self.wake(id);
		id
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
