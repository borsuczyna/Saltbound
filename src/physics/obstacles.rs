//! Static obstacles that are not rocks: the trunks of the palms (src/world/flora). Capsules on one
//! fixed body in the solver's world, in the fixed group, so the player's capsule walks round them
//! and thrown stones bounce off. They have no owner among the engine's bodies: contacts with them
//! only count as touching something (engine/contacts.rs).

use glam::Vec3;
use rapier3d::dynamics::{RigidBodyBuilder, RigidBodyHandle};
use rapier3d::geometry::ColliderBuilder;
use rapier3d::pipeline::PhysicsWorld;

use super::groups;
use super::rapier_glue::to_vector;

/// Bark grips; a stone thrown at a trunk comes back a little.
const FRICTION: f32 = 0.7;
const RESTITUTION: f32 = 0.25;

#[derive(Clone, Copy, Debug)]
pub struct Capsule {
	pub from: Vec3,
	pub to: Vec3,
	pub radius: f32,
}

#[derive(Default)]
pub struct StaticObstacles {
	body: Option<RigidBodyHandle>,
}

impl StaticObstacles {
	/// Takes the previous obstacles out of the world and puts `capsules` in.
	pub fn replace(&mut self, world: &mut PhysicsWorld, capsules: &[Capsule]) {
		if let Some(body) = self.body.take() {
			world.remove_body(body);
		}
		if capsules.is_empty() {
			return;
		}
		let body = world.insert_body(RigidBodyBuilder::fixed());
		for capsule in capsules {
			let collider = ColliderBuilder::capsule_from_endpoints(
				to_vector(capsule.from.as_dvec3()),
				to_vector(capsule.to.as_dvec3()),
				capsule.radius,
			)
			.friction(FRICTION)
			.restitution(RESTITUTION)
			.collision_groups(groups::FIXED_BODY);
			world.insert_collider(collider, Some(body));
		}
		self.body = Some(body);
	}
}
