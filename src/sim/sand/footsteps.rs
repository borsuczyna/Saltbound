//! Gait model that turns the walking player's feet position into alternating left / right
//! footprint stamps along the walking direction.

use glam::{Vec2, Vec3};

use super::detail_stamps::Stamp;

/// Below this ground speed (m/s) the player is standing: no new prints.
const MIN_WALK_SPEED: f32 = 0.25;
/// A jump in position larger than this (m) in one frame is a teleport, not a step.
const TELEPORT_DISTANCE: f32 = 1.5;
/// Lateral distance of each foot from the walking line (m).
const FOOT_SPACING: f32 = 0.09;
/// Toe-out angle of a relaxed gait (radians, mirrored for the left foot).
const TOE_OUT: f32 = 0.12;
/// Random yaw jitter of each print (radians) and its placement jitter (m).
const YAW_JITTER: f32 = 0.06;
const PLACEMENT_JITTER: f32 = 0.012;

pub struct FootstepTracker {
	previous_feet: Option<Vec3>,
	/// Distance walked since the last print (m).
	travelled: f32,
	/// Side of the next print: +1 right, -1 left.
	next_side: f32,
	/// Smoothed ground speed (m/s).
	speed: f32,
	random_state: u32,
}

impl FootstepTracker {
	pub fn new() -> Self {
		Self { previous_feet: None, travelled: 0.0, next_side: 1.0, speed: 0.0, random_state: 0x9e37_79b9 }
	}

	pub fn reset(&mut self) {
		*self = Self::new();
	}

	/// Step length of one foot fall for a ground speed: longer strides when running.
	fn step_length(speed: f32) -> f32 {
		(0.45 + 0.15 * speed).clamp(0.6, 1.4)
	}

	fn random_signed(&mut self) -> f32 {
		self.random_state ^= self.random_state << 13;
		self.random_state ^= self.random_state >> 17;
		self.random_state ^= self.random_state << 5;
		(self.random_state as f32 / u32::MAX as f32) * 2.0 - 1.0
	}

	/// Advances the gait by one frame and returns the prints placed during it.
	pub fn update(&mut self, feet: Vec3, walking: bool, frame_dt: f32) -> Vec<Stamp> {
		let mut prints = Vec::new();
		let previous = self.previous_feet.replace(feet);
		let Some(previous) = previous.filter(|_| walking) else {
			self.travelled = 0.0;
			return prints;
		};

		let movement = Vec2::new(feet.x - previous.x, feet.z - previous.z);
		let distance = movement.length();
		if distance > TELEPORT_DISTANCE {
			self.travelled = 0.0;
			return prints;
		}
		let frame_speed = distance / frame_dt.max(1.0e-4);
		self.speed += (frame_speed - self.speed) * (1.0 - (-8.0 * frame_dt).exp());
		if self.speed < MIN_WALK_SPEED {
			return prints;
		}

		let direction = movement / distance.max(1.0e-6);
		self.travelled += distance;
		let step = Self::step_length(self.speed);
		while self.travelled >= step {
			self.travelled -= step;
			// The print lands where the body was when that step completed.
			let landing = Vec2::new(feet.x, feet.z) - direction * self.travelled;
			prints.push(self.place_print(landing, direction));
		}
		prints
	}

	fn place_print(&mut self, landing: Vec2, walking_direction: Vec2) -> Stamp {
		let side = self.next_side;
		self.next_side = -side;

		let right = Vec2::new(-walking_direction.y, walking_direction.x);
		let yaw = side * TOE_OUT + YAW_JITTER * self.random_signed();
		let foot_direction = Vec2::from_angle(yaw).rotate(walking_direction);
		let jitter = Vec2::new(self.random_signed(), self.random_signed()) * PLACEMENT_JITTER;
		let center = landing + right * (side * FOOT_SPACING) + jitter;

		// Running lands harder on heel and toes.
		let depth_scale = 1.0 + 0.3 * ((self.speed - 3.5) / 3.0).clamp(0.0, 1.0);
		Stamp::foot(center, foot_direction, side, depth_scale)
	}
}
