// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Visitor.ts

//! The player as an upright capsule. Slides along rocks, steps onto low ones, kicks light things
//! aside and leans against heavy ones with limited force. Sand is not part of this: the player
//! follows the ground with the sand height and only rocks block the capsule.

use std::collections::HashMap;

use glam::DVec3;
use rapier3d::control::{CharacterCollision, CharacterLength, KinematicCharacterController};
use rapier3d::dynamics::{RigidBodyBuilder, RigidBodyHandle};
use rapier3d::geometry::{Capsule, ColliderBuilder, ColliderHandle, Ray};
use rapier3d::parry::query::ShapeCastOptions;
use rapier3d::math::{Pose, Vector};
use rapier3d::pipeline::{PhysicsWorld, QueryFilter};

use super::groups;
use super::math::clamp;
use super::rapier_glue::{from_vector, to_vector};
use super::rigid::Rigid;

const STEP: f64 = 0.38;
const SKIN: f64 = 0.015;
/// Steepest ground a foot stands on, as the vertical part of its normal (52 degrees).
const WALKABLE: f64 = 0.615_661_475_325_658;
/// Strength of a person leaning against a boulder, N.
const PUSH: f64 = 650.0;
/// Distances beyond the face of a rock where a foot may find a hold, metres.
const FOOTHOLDS: [f64; 3] = [0.06, 0.12, 0.2];
/// Where the capsule waits while nobody uses it.
const PARKED: DVec3 = DVec3::new(0.0, -50.0, 0.0);

pub struct Visitor {
	controller: KinematicCharacterController,
	body: RigidBodyHandle,
	shell: ColliderHandle,
	radius: f64,
	height: f64,
	at: DVec3,
	next: DVec3,
	/// Frames since the visitor moved last; the capsule leaves the world when nobody uses it.
	idle: u32,
	/// True when the last move ended on top of a rock.
	pub on_rock: bool,
}

/// The rocks the visitor can push: collider owners and the bodies themselves.
pub struct Touchable<'a> {
	pub owners: &'a HashMap<ColliderHandle, usize>,
	pub bodies: &'a mut [Rigid],
}

fn feeler() -> QueryFilter<'static> {
	QueryFilter::default().groups(groups::FEELER_QUERY)
}

fn cast(distance: f64) -> ShapeCastOptions {
	ShapeCastOptions { max_time_of_impact: distance as f32, stop_at_penetration: true, ..ShapeCastOptions::default() }
}

impl Visitor {
	pub fn new(world: &mut PhysicsWorld) -> Self {
		let controller = KinematicCharacterController {
			offset: CharacterLength::Absolute(SKIN as f32),
			// Rapier steps up only from ground it knows itself, and the sand is not part of its
			// world: `climb` does the stepping instead.
			max_slope_climb_angle: 52f32.to_radians(),
			min_slope_slide_angle: 60f32.to_radians(),
			snap_to_ground: None,
			autostep: None,
			..KinematicCharacterController::default()
		};
		let body = world.insert_body(RigidBodyBuilder::kinematic_position_based().translation(to_vector(PARKED)));
		let mut visitor = Self {
			controller,
			body,
			shell: ColliderHandle::invalid(),
			radius: 0.25,
			height: 1.7,
			at: PARKED,
			next: PARKED,
			idle: 1000,
			on_rock: false,
		};
		visitor.shell = visitor.make_shell(world);
		visitor
	}

	fn half(&self) -> f64 {
		(self.height / 2.0 - self.radius).max(0.02)
	}

	fn shape(&self) -> Capsule {
		Capsule::new_y(self.half() as f32, self.radius as f32)
	}

	fn make_shell(&self, world: &mut PhysicsWorld) -> ColliderHandle {
		let shell = ColliderBuilder::capsule_y(self.half() as f32, self.radius as f32)
			.collision_groups(groups::VISITOR_SHELL)
			.friction(0.3)
			.restitution(0.1)
			.density(0.0);
		world.insert_collider(shell, Some(self.body))
	}

	/// `from` is the point between the feet. Returns the displacement that is free.
	pub fn move_capsule(
		&mut self,
		world: &mut PhysicsWorld,
		touch: Touchable,
		from: DVec3,
		d: DVec3,
		radius: f64,
		height: f64,
		dt: f64,
	) -> DVec3 {
		// The bottom stays at the feet whatever the height; a head that bobs by a centimetre is not
		// worth a new capsule every frame.
		let tall = height.max(2.0 * radius + 0.05);
		if (radius - self.radius).abs() > 1e-4 || (tall - self.height).abs() > 0.02 {
			self.radius = radius;
			self.height = tall;
			world.remove_collider(self.shell);
			self.shell = self.make_shell(world);
		}
		let mut centre = DVec3::new(from.x, from.y + self.height / 2.0, from.z);
		// A stone may have rolled into the visitor since the last move: back off first.
		let free = self.escape(world, centre);
		centre += free;
		let shape = self.shape();
		// Up, along, down: one combined move would let the downward wish of following the sand
		// press the rounded bottom against every edge and stall there.
		let mut y = 0.0;
		if d.y > 0.0 {
			let roof = world.cast_shape(&pose(centre), Vector::Y, &shape, cast(d.y), feeler());
			y = roof.map_or(d.y, |(_, hit)| (hit.time_of_impact as f64 - SKIN).max(0.0));
		}
		let at = DVec3::new(centre.x, centre.y + y, centre.z);
		let (mut out, collisions) = self.slide(world, &shape, at, DVec3::new(d.x, 0.0, d.z), dt);
		self.lean(touch, &collisions, d, dt);
		self.stretch(world, &shape, &collisions, at, d, &mut out);
		if d.y < 0.05 {
			self.climb(world, &shape, at, d, &mut out, dt);
		}
		y += out.y;
		self.on_rock = false;
		let fall = y - d.y;
		if fall > 0.0 {
			let foot = at + out;
			let floor = world.cast_shape(&pose(foot), -Vector::Y, &shape, cast(fall + SKIN), feeler());
			match floor {
				Some((_, hit)) if (hit.time_of_impact as f64) - SKIN < fall => {
					y -= (hit.time_of_impact as f64 - SKIN).max(0.0);
					self.on_rock = true;
				}
				_ => y = d.y,
			}
		}
		out.x += free.x;
		out.y = y + free.y;
		out.z += free.z;
		let jump = (from.x - self.next.x).hypot(from.z - self.next.z) > 0.5 || self.idle > 20;
		if jump {
			self.place(world, centre);
		}
		self.next = DVec3::new(from.x + out.x, from.y + out.y + self.height / 2.0, from.z + out.z);
		self.idle = 0;
		out
	}

	/// The controller's slide along everything that stops the visitor, with what it ran into.
	fn slide(&self, world: &PhysicsWorld, shape: &Capsule, at: DVec3, wish: DVec3, dt: f64) -> (DVec3, Vec<CharacterCollision>) {
		let mut collisions = Vec::new();
		let queries = world.query_pipeline_with_filter(feeler());
		let movement = self.controller.move_shape(dt as f32, &queries, shape, &pose(at), to_vector(wish), |c| collisions.push(c));
		(from_vector(movement.translation), collisions)
	}

	fn place(&mut self, world: &mut PhysicsWorld, at: DVec3) {
		self.at = at;
		if let Some(body) = world.bodies.get_mut(self.body) {
			body.set_translation(to_vector(at), true);
		}
	}

	/// Pushes heavy loose stones that stand in the way.
	fn lean(&self, touch: Touchable, collisions: &[CharacterCollision], d: DVec3, dt: f64) {
		let walk = d.x.hypot(d.z);
		if walk < 1e-5 || dt <= 0.0 {
			return;
		}
		let speed = walk / dt;
		for c in collisions {
			let Some(&id) = touch.owners.get(&c.handle) else { continue };
			let b = &mut touch.bodies[id];
			if b.fixed {
				continue;
			}
			// Standing on a stone does not push it.
			if c.hit.normal1.y.abs() > 0.75 {
				continue;
			}
			let fastest = clamp(62.0 / b.mass, 0.35, 1.6);
			let v = speed.min(fastest);
			let witness = from_vector(c.hit.witness1);
			let s = &mut b.shove;
			s.x = d.x / walk * v;
			s.z = d.z / walk * v;
			s.force = PUSH;
			// Hands reach above the middle, which makes boulders roll rather than slide.
			s.at = DVec3::new(witness.x, witness.y.max(b.p.y + 0.55 * b.shape.mean_radius), witness.z);
			s.time = 0.06;
		}
	}

	/// On walkable rock the controller turns a level wish into a climb along the slope and keeps
	/// only the part of the way that lies in it, so every slope, and every edge the rounded bottom
	/// rides over, would leave the walk short. The missing part is added along the slope where it
	/// is free.
	fn stretch(&self, world: &PhysicsWorld, shape: &Capsule, collisions: &[CharacterCollision], at: DVec3, d: DVec3, out: &mut DVec3) {
		let walk = d.x.hypot(d.z);
		let got = out.x.hypot(out.z);
		if out.y <= 1e-6 || walk < 1e-5 || got >= walk || got < 0.5 * walk {
			return;
		}
		if collisions.iter().any(|c| (c.hit.normal1.y as f64) < WALKABLE) {
			return;
		}
		let k = walk / got - 1.0;
		let extra = *out * k;
		let length = extra.length();
		let direction = extra / length;
		let end = at + *out;
		let hit = world.cast_shape(&pose(end), to_vector(direction), shape, cast(length + SKIN), feeler());
		let s = hit.map_or(length, |(_, hit)| (hit.time_of_impact as f64 - SKIN).max(0.0));
		*out += direction * s;
	}

	/// Steps onto a rock that stopped the capsule: a walkable top no higher than a step just beyond
	/// the face, room to rise, and room to go on up there. Steep faces are not stairs, so nobody
	/// walks up a boulder in small steps.
	fn climb(&self, world: &PhysicsWorld, shape: &Capsule, at: DVec3, d: DVec3, out: &mut DVec3, dt: f64) {
		let walk = d.x.hypot(d.z);
		if walk < 1e-5 || out.x * d.x + out.z * d.z > 0.99 * walk * walk {
			return;
		}
		let (dx, dz) = (d.x / walk, d.z / walk);
		let ahead_direction = Vector::new(dx as f32, 0.0, dz as f32);
		let Some((_, face)) = world.cast_shape(&pose(at), ahead_direction, shape, cast(walk + SKIN + 0.005), feeler()) else {
			return;
		};
		if (face.normal1.x as f64) * dx + (face.normal1.z as f64) * dz > -0.2 {
			return;
		}
		let feet = at.y - self.height / 2.0;
		let start = STEP + 0.03;
		let witness = from_vector(face.witness1);
		// A foot needs a hold somewhere within its length beyond the face; rock higher than a step
		// anywhere on the way means there is no step.
		let mut rise = -1.0;
		for beyond in FOOTHOLDS {
			let origin = DVec3::new(witness.x + dx * beyond, feet + start, witness.z + dz * beyond);
			let ray = Ray::new(to_vector(origin), -Vector::Y);
			let Some((_, top)) = world.cast_ray_and_get_normal(&ray, (start + 0.02) as f32, true, feeler()) else { continue };
			if top.time_of_impact < 1e-3 {
				return;
			}
			if (top.normal.y as f64) < WALKABLE {
				continue;
			}
			rise = start - top.time_of_impact as f64 + SKIN;
			break;
		}
		if rise <= 0.0 || rise > STEP + SKIN {
			return;
		}
		if world.cast_shape(&pose(at), Vector::Y, shape, cast(rise), feeler()).is_some() {
			return;
		}
		let raised = DVec3::new(at.x, at.y + rise, at.z);
		// A step is taken in one go: at least far enough to stand on the edge.
		let reach = walk.max(face.time_of_impact as f64 + 0.005);
		let (ahead, _) = self.slide(world, shape, raised, DVec3::new(dx * reach, 0.0, dz * reach), dt);
		if ahead.x * dx + ahead.z * dz <= out.x * dx + out.z * dz + 1e-4 {
			return;
		}
		let foot = DVec3::new(raised.x + ahead.x, raised.y, raised.z + ahead.z);
		let Some((_, below)) = world.cast_shape(&pose(foot), -Vector::Y, shape, cast(rise + 0.02), feeler()) else {
			return;
		};
		*out = DVec3::new(ahead.x, rise - (below.time_of_impact as f64 - SKIN).max(0.0), ahead.z);
	}

	/// Shortest way out of everything that overlaps the capsule, at most a few centimetres per call.
	fn escape(&self, world: &PhysicsWorld, centre: DVec3) -> DVec3 {
		let mut out = DVec3::ZERO;
		let shape = self.shape();
		let at = pose(centre);
		for (_, collider) in world.intersect_shape(at, &shape, feeler()) {
			let Ok(Some(contact)) = rapier3d::parry::query::contact(collider.position(), collider.shape(), &at, &shape, 0.0) else {
				continue;
			};
			if contact.dist < -0.001 {
				let s = (-contact.dist as f64).min(0.04);
				let n = from_vector(contact.normal1);
				out.x += n.x * s;
				out.z += n.z * s;
				if n.y > 0.5 {
					out.y += n.y * s;
				}
			}
		}
		out
	}

	/// Moves the capsule that light things bounce off; `share` of the way is done after this sub-step.
	pub fn advance(&self, world: &mut PhysicsWorld, share: f64) {
		if self.idle > 20 {
			return;
		}
		if let Some(body) = world.bodies.get_mut(self.body) {
			body.set_next_kinematic_translation(to_vector(self.at + (self.next - self.at) * share));
		}
	}

	pub fn end_frame(&mut self, world: &mut PhysicsWorld) {
		if self.idle <= 20 {
			self.at = self.next;
		}
		self.idle += 1;
		if self.idle == 21 {
			self.place(world, PARKED);
		}
	}
}

fn pose(at: DVec3) -> Pose {
	Pose::from_translation(to_vector(at))
}
