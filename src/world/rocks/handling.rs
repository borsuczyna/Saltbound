//! Lifting and throwing rocks (reference film 23 s and 136 s).
//!
//! Aiming at a rock within reach and pressing the grab key lifts it when it is light enough
//! (`RockInstance::movable`, under 30 kg); heavier rocks only answer with a "too heavy" hint. The
//! lifted rock first leaves its imprint (the hole of its embedded part, one frame at its resting
//! pose), then it is carried in front of the camera. Releasing the key throws it along the view
//! with a fixed throw energy, so heavy rocks fly slower, plus the hand's own velocity.

use glam::{Vec2, Vec3};

use super::dynamics::{contact_imprint, sand_penetration, sand_response, RockDynamics};
use super::sand_contact::RockImprint;
use super::RockInstance;
use crate::world::heightfield::HeightField;

/// Farthest rock surface that can be grabbed (m).
pub const GRAB_REACH: f32 = 2.6;
/// Kinetic energy of a throw (J): a 1 kg cobble leaves at about 11 m/s, a 25 kg rock at 2 m/s.
const THROW_ENERGY: f32 = 60.0;
const MIN_THROW_SPEED: f32 = 1.5;
const MAX_THROW_SPEED: f32 = 11.0;
/// Share of the hand's own velocity added to the throw.
const HAND_VELOCITY_SHARE: f32 = 0.8;
/// Carry pose: in front of and below the eye, beyond the rock's radius.
const CARRY_DISTANCE: f32 = 0.5;
const CARRY_DROP: f32 = 0.3;
const CARRY_FOLLOW_RATE: f32 = 14.0;
const HINT_SECONDS: f32 = 2.5;
/// A held rock this close to the sand touches it (m).
const SAND_TOUCH_GAP: f32 = 0.004;

struct HeldRock {
	instance: usize,
	/// The rock still lies at its resting pose this frame (its lift imprint is being stamped).
	lifting: bool,
	velocity: Vec3,
}

/// The camera the hand belongs to.
#[derive(Clone, Copy)]
pub struct Hand {
	pub eye: Vec3,
	pub forward: Vec3,
	/// Velocity of the eye (m/s), added to throws.
	pub velocity: Vec3,
}

/// Player strength options (panel "Rocks" tab).
#[derive(Clone, Copy)]
pub struct HandlingSettings {
	/// Lift every rock, whatever its mass.
	pub lift_any_weight: bool,
	/// Multiplier of the throw energy (1 = a person's throw).
	pub throw_strength: f32,
}

impl Default for HandlingSettings {
	fn default() -> Self {
		Self { lift_any_weight: false, throw_strength: 1.0 }
	}
}

#[derive(Default)]
pub struct RockHandling {
	pub settings: HandlingSettings,
	held: Option<HeldRock>,
	hint: Option<(String, f32)>,
}

impl RockHandling {
	pub fn held_instance(&self) -> Option<usize> {
		self.held.as_ref().map(|held| held.instance)
	}

	/// Short message for the window title ("too heavy to lift").
	pub fn hint(&self) -> Option<&str> {
		self.hint.as_ref().map(|(text, _)| text.as_str())
	}

	pub fn clear(&mut self) {
		self.held = None;
		self.hint = None;
	}

	/// Tries to lift the rock under the reticle. Returns true when a rock was lifted.
	pub fn grab(&mut self, hand: Hand, rocks: &[RockInstance], dynamics: &mut RockDynamics, imprints: &mut Vec<RockImprint>) -> bool {
		if self.held.is_some() {
			return false;
		}
		let Some(instance) = aimed_rock(hand, rocks) else { return false };
		let rock = &rocks[instance];
		if !rock.movable && !self.settings.lift_any_weight {
			self.hint = Some((format!("This rock is too heavy to lift ({:.0} kg)", rock.mass), HINT_SECONDS));
			return false;
		}

		self.lift(instance, rocks, dynamics, imprints);
		true
	}

	/// Lifts `instance` into the hand: a resting rock first leaves the hole of its embedded part.
	fn lift(&mut self, instance: usize, rocks: &[RockInstance], dynamics: &mut RockDynamics, imprints: &mut Vec<RockImprint>) {
		let rock = &rocks[instance];
		let was_resting = !dynamics.is_moving(instance);
		dynamics.remove(instance);
		if was_resting {
			// The embedded part leaves a hole; its sand goes to a rim around it.
			imprints.push(RockImprint {
				instance,
				center: rock.center,
				radius: rock.radius,
				sink: 0.0,
				direction: Vec2::ZERO,
				plough: 0.0,
				ejected_fraction: 0.0,
				eject_speed: 0.0,
			});
		}
		self.held = Some(HeldRock { instance, lifting: was_resting, velocity: Vec3::ZERO });
	}

	/// Carries the held rock towards the carry pose. It cannot pass through the sand: held against
	/// it, it is dragged over it and leaves its trace every frame. Returns true when it moved.
	pub fn carry(
		&mut self,
		hand: Hand,
		rocks: &mut [RockInstance],
		field: &HeightField,
		dynamics: &RockDynamics,
		imprints: &mut Vec<RockImprint>,
		dt: f32,
	) -> bool {
		if let Some((_, seconds)) = self.hint.as_mut() {
			*seconds -= dt;
			if *seconds <= 0.0 {
				self.hint = None;
			}
		}
		let Some(held) = self.held.as_mut() else { return false };
		if held.lifting {
			held.lifting = false;
			return false;
		}

		let rock = &mut rocks[held.instance];
		let target = hand.eye + hand.forward * (CARRY_DISTANCE + rock.radius) - Vec3::Y * CARRY_DROP;
		let follow = 1.0 - (-CARRY_FOLLOW_RATE * dt).exp();
		let previous = rock.center;
		rock.center = previous.lerp(target, follow);
		let penetration = sand_penetration(rock, dynamics.shape_points(rock.archetype), field);
		if penetration > -SAND_TOUCH_GAP {
			rock.center.y += penetration.max(0.0);
			let velocity = (rock.center - previous) / dt.max(1.0e-4);
			let response = sand_response(field, Vec2::new(rock.center.x, rock.center.z));
			imprints.push(contact_imprint(held.instance, rock, Vec2::new(velocity.x, velocity.z), response));
		}
		held.velocity = (rock.center - previous) / dt.max(1.0e-4);
		true
	}

	/// Throws the held rock along the view. Returns the thrown instance.
	pub fn throw(&mut self, hand: Hand, rocks: &[RockInstance], dynamics: &mut RockDynamics) -> Option<usize> {
		let held = self.held.take()?;
		let rock = &rocks[held.instance];
		let energy = THROW_ENERGY * self.settings.throw_strength.max(0.0);
		// A stronger arm also raises the top speed of light rocks (up to 3x at 9x strength).
		let top_speed = MAX_THROW_SPEED * self.settings.throw_strength.sqrt().clamp(1.0, 3.0);
		let speed = (2.0 * energy / rock.mass.max(0.1)).sqrt().clamp(MIN_THROW_SPEED, top_speed);
		let velocity = hand.forward * speed + (hand.velocity + held.velocity) * HAND_VELOCITY_SHARE;
		// Released from the fingertips: a forward spin about the horizontal axis.
		let spin_axis = hand.forward.cross(Vec3::Y).normalize_or_zero();
		let angular_velocity = -spin_axis * speed / rock.radius.max(0.05) * 0.25;
		dynamics.launch(held.instance, velocity, angular_velocity);
		Some(held.instance)
	}

	/// Lifts a given rock without aiming or weight check (scripted presets).
	pub fn take(&mut self, instance: usize, rocks: &[RockInstance], dynamics: &mut RockDynamics, imprints: &mut Vec<RockImprint>) {
		if self.held.is_none() {
			self.lift(instance, rocks, dynamics, imprints);
		}
	}
}

/// The rock whose bounding sphere the view ray meets first within reach.
fn aimed_rock(hand: Hand, rocks: &[RockInstance]) -> Option<usize> {
	let mut best: Option<(usize, f32)> = None;
	for (index, rock) in rocks.iter().enumerate() {
		// The bounding sphere is generous; 80 % of it follows the visible body more closely.
		let radius = 0.8 * rock.radius;
		let to_center = rock.center - hand.eye;
		let along = to_center.dot(hand.forward);
		let miss_squared = to_center.length_squared() - along * along;
		if along < 0.0 || miss_squared > radius * radius {
			continue;
		}
		let entry = along - (radius * radius - miss_squared).sqrt();
		if entry > GRAB_REACH {
			continue;
		}
		if best.map_or(true, |(_, distance)| entry < distance) {
			best = Some((index, entry));
		}
	}
	best.map(|(index, _)| index)
}
