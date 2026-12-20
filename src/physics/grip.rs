// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/app/controls/Grip.ts, src/app/controls/motion.ts (Spring)

//! Whatever the hand carries: a stone stays under the reticle at a comfortable distance, never
//! closer to the sand than it was taken from it, never through what stands behind it, and shows
//! the player the same face when the view turns. Saltbound has no mouse wheel, tipping or charged
//! throw: the E key takes, carries and throws (see `world::rocks::handling`).

use glam::DVec3;

use super::math::{clamp, smoothstep};
use super::rock_bodies::{BodyHit, RockBodies};

/// Farthest a stone is carried, eye to stone in metres: in the middle of the picture 1.6 m ahead
/// and 0.2 m above the sand, about 2.1 m from the eyes.
const CARRY: f64 = 2.4;
/// Nothing stands farther behind a stone than this, metres.
const FAR: f64 = 50.0;

/// A value that follows its target like a critically damped spring.
#[derive(Clone, Copy, Default)]
struct Spring {
	value: f64,
	velocity: f64,
}

impl Spring {
	fn step(&mut self, target: f64, rate: f64, dt: f64) -> f64 {
		let e = (-rate * dt).exp();
		let a = self.value - target;
		let b = self.velocity + rate * a;
		let k = a + b * dt;
		self.value = target + k * e;
		self.velocity = (b - rate * k) * e;
		self.value
	}

	fn snap(&mut self, value: f64) {
		self.value = value;
		self.velocity = 0.0;
	}
}

/// The eye and the view of the player this frame.
#[derive(Clone, Copy)]
pub struct View {
	pub eye: DVec3,
	/// Unit vector along the view.
	pub ray: DVec3,
	pub yaw: f64,
}

#[derive(Default)]
pub struct Grip {
	pub active: bool,
	pub body: usize,
	pub mass: f64,
	pub radius: f64,
	/// Where the grabbed point should be.
	pub point: DVec3,
	goal: f64,
	near: f64,
	range: Spring,
	/// What stands behind the stone limits how far it may be pushed.
	wall: Spring,
	offset: DVec3,
	lift: f64,
	yaw0: f64,
}

impl Grip {
	/// Takes a body that the view has hit. False when the world refuses.
	pub fn take(&mut self, world: &mut RockBodies, hit: &BodyHit, view: View, reach: f64) -> bool {
		if !world.grab(hit.body, hit.point) {
			return false;
		}
		let d = (hit.point - view.eye).length();
		// Picked at its edge, the stone is not exactly on the straight ray.
		self.offset = hit.point - view.eye - view.ray * d;
		self.active = true;
		self.body = hit.body;
		self.mass = hit.mass;
		self.radius = hit.radius;
		self.near = 0.5 + 1.5 * hit.radius;
		// Coming a little closer lifts the stone out of the sand and shows that it is held.
		self.goal = clamp(0.82 * d, self.near, self.near.max(CARRY.min(reach * 0.62)));
		self.range.snap(d);
		self.wall.snap(d + 1.0);
		self.lift = clamp(hit.point.y - world.sample(hit.point.x, hit.point.z).sand, 0.02, 2.0 * hit.radius);
		self.yaw0 = view.yaw;
		self.point = hit.point;
		true
	}

	/// Follows the view. Returns false when the stone slipped out of the hands.
	pub fn update(&mut self, world: &mut RockBodies, view: View, dt: f64) -> bool {
		if !self.active {
			return true;
		}
		if world.held() != Some(self.body) {
			self.active = false;
			return false;
		}
		self.offset *= (-9.0 * dt).exp();

		let wall = match world.cast_body(view.eye, view.ray, FAR) {
			Some(hit) => hit.distance - self.radius * 0.8,
			None => match world.ground(view.eye, view.ray, FAR) {
				Some(bed) => {
					// Distance at which the hand is still as high above the bed as it was when it took the stone.
					let over = (view.eye.y - bed.y).max(0.05);
					(view.eye - bed).length() * (1.0 - self.lift / over).max(0.2)
				}
				None => FAR,
			},
		};
		let rate = if wall < self.wall.value { 30.0 } else { 12.0 };
		self.wall.step(wall.min(FAR), rate, dt);
		self.range.step(self.goal, 13.0, dt);
		let d = self.range.value.min(self.wall.value).max(0.35);
		let mut point = view.eye + view.ray * d + self.offset;
		let floor = world.sample(point.x, point.z).sand + self.lift * 0.8;
		point.y = point.y.max(floor);
		self.point = point;
		world.hold(point, view.yaw - self.yaw0, 0.0, 0.0);
		true
	}

	/// Throws along the line of sight with `speed` m/s, plus the player's own velocity.
	pub fn hurl(&mut self, world: &mut RockBodies, view: View, walk: DVec3, speed: f64) -> f64 {
		let ray = view.ray;
		let loft = 0.16 * (1.0 - smoothstep(0.1, 0.6, ray.y.abs()));
		let n = speed / DVec3::new(ray.x, ray.y + loft, ray.z).length();
		let velocity = DVec3::new(ray.x * n + walk.x, (ray.y + loft) * n, ray.z * n + walk.z);
		self.active = false;
		world.release(Some(velocity));
		velocity.length()
	}

	/// Opens the hand without any push.
	pub fn drop(&mut self, world: &mut RockBodies) {
		if self.active {
			self.active = false;
			world.release(None);
		}
	}
}
