//! Lifting, carrying and throwing rocks with the E key (reference film 23 s and 136 s), on top of
//! the body physics (`physics::grip`, `physics::carry`).
//!
//! Pressing E while the reticle rests on a stone within reach takes it into the hands: a light
//! one is lifted and carried, one too heavy to lift (over 80 kg) is dragged or rolled, and one too
//! heavy even for that only answers with a hint. Releasing E throws the stone along the view as
//! fast as an arm can throw that mass (swash `throwLimit`), scaled by the throw strength of the
//! Rocks tab; a dragged stone is just let go. "Lift any weight" is swash's god mode: every stone
//! can be taken, a fixed boulder comes loose at the first grip, and it still weighs what it weighs.

use glam::{DVec3, Vec3};

use crate::physics::carry::{throw_limit_of, MAX_MASS};
use crate::physics::grip::{Grip, View};
use crate::physics::rock_bodies::RockBodies;

/// Farthest rock surface that can be grabbed (m).
pub const GRAB_REACH: f32 = 2.6;
/// Fastest throw however strong the arm is set, m/s.
const FASTEST_THROW: f64 = 48.0;
const HINT_SECONDS: f32 = 2.5;

/// The camera the hand belongs to.
#[derive(Clone, Copy)]
pub struct Hand {
	pub eye: Vec3,
	pub forward: Vec3,
	/// Velocity of the eye (m/s), added to throws.
	pub velocity: Vec3,
}

impl Hand {
	fn view(&self) -> View {
		let ray = self.forward.as_dvec3().normalize_or(DVec3::NEG_Z);
		View { eye: self.eye.as_dvec3(), ray, yaw: (-ray.x).atan2(-ray.z) }
	}
}

/// Player strength options (panel "Rocks" tab).
#[derive(Clone, Copy)]
pub struct HandlingSettings {
	/// Lift every rock, whatever its mass (swash god mode).
	pub lift_any_weight: bool,
	/// Multiplier of the throw energy (1 = a person's throw); the speed grows with its root.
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
	grip: Grip,
	hint: Option<(String, f32)>,
}

impl RockHandling {
	/// Short message for the window title ("too heavy to lift").
	pub fn hint(&self) -> Option<&str> {
		self.hint.as_ref().map(|(text, _)| text.as_str())
	}

	pub fn clear(&mut self) {
		self.grip = Grip::default();
		self.hint = None;
	}

	/// Takes, carries or throws for one frame. Run before the physics step.
	pub fn update(&mut self, bodies: &mut RockBodies, hand: Hand, pressed: bool, held: bool, dt: f32) {
		bodies.set_god(self.settings.lift_any_weight);
		if let Some((_, seconds)) = self.hint.as_mut() {
			*seconds -= dt;
			if *seconds <= 0.0 {
				self.hint = None;
			}
		}
		if pressed && !self.grip.active {
			self.grab(bodies, hand);
		}
		if !self.grip.active {
			return;
		}
		if !held {
			self.throw(bodies, hand);
		} else if !self.grip.update(bodies, hand.view(), dt as f64) {
			self.show("The rock slipped out of your hands".to_string());
		}
	}

	/// Tries to take the rock under the reticle.
	fn grab(&mut self, bodies: &mut RockBodies, hand: Hand) {
		let view = hand.view();
		let Some(hit) = bodies.pick_body(view.eye, view.ray, GRAB_REACH as f64) else { return };
		if !hit.grabbable {
			let mass = bodies.mass_of(hit.body);
			self.show(format!("This rock is too heavy to lift ({mass:.0} kg)"));
			return;
		}
		self.grip.take(bodies, &hit, view, GRAB_REACH as f64);
	}

	/// Throws the held rock along the view; one that was only dragged is let go.
	fn throw(&mut self, bodies: &mut RockBodies, hand: Hand) {
		let god = bodies.god();
		if self.grip.mass > MAX_MASS && !god {
			self.grip.drop(bodies);
			return;
		}
		let strength = self.settings.throw_strength.max(0.0) as f64;
		let speed = (throw_limit_of(self.grip.mass, god) * strength.sqrt()).min(FASTEST_THROW);
		self.grip.hurl(bodies, hand.view(), hand.velocity.as_dvec3(), speed);
	}

	fn show(&mut self, text: String) {
		self.hint = Some((text, HINT_SECONDS));
	}

	/// Lifts a given rock without aiming or weight check (scripted presets).
	pub fn take(&mut self, bodies: &mut RockBodies, instance: usize, hand: Hand) {
		if self.grip.active {
			return;
		}
		if let Some(hit) = bodies.hit_at_centre(instance, hand.eye.as_dvec3()) {
			self.grip.take(bodies, &hit, hand.view(), GRAB_REACH as f64);
		}
	}

	/// Throws the held rock along `hand.forward` (scripted presets).
	pub fn script_throw(&mut self, bodies: &mut RockBodies, hand: Hand) {
		if self.grip.active {
			self.throw(bodies, hand);
		}
	}
}
