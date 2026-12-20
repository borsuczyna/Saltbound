//! First-person movement and swimming. The feet follow the live sand surface; rocks stop the
//! player as an upright capsule in the body physics (swash `Visitor.ts`), which also lets them
//! stand on stones, step onto low ones and lean against loose ones.

use glam::{Vec2, Vec3};
use winit::keyboard::KeyCode;

use crate::camera::Camera;
use crate::input::Input;

const STANDING_EYE: f32 = 1.75;
const CROUCHING_EYE: f32 = 1.15;
const GRAVITY: f32 = 9.81;
const STEP_HEIGHT: f32 = 0.6;
const SWIM_DEPTH: f32 = 1.15;
/// Radius of the capsule that rocks stop, metres.
const RADIUS: f32 = 0.25;
/// The capsule reaches this far above the eyes, metres.
const HEAD: f32 = 0.1;
/// Walking down sand, the feet follow drops up to this height instead of falling, metres.
const SNAP: f32 = 0.3;

/// What the player stands on and runs into.
pub trait PlayerWorld {
	fn sand_height(&self, at: Vec2) -> f32;
	fn water_depth(&self, at: Vec2) -> f32;
	fn water_surface(&self, at: Vec2) -> Option<f32>;
	/// The part of `displacement` that rocks leave free for a capsule standing at `feet`, and
	/// whether it ended standing on a rock. Sand never stops the capsule.
	fn move_capsule(&mut self, feet: Vec3, displacement: Vec3, radius: f32, height: f32, dt: f32) -> (Vec3, bool);
}

pub struct Player {
	pub feet: Vec3,
	pub velocity: Vec3,
	pub fly_mode: bool,
	pub swimming: bool,
	pub on_ground: bool,
	eye_height: f32,
}

impl Player {
	pub fn new(feet: Vec3) -> Self {
		Self {
			feet,
			velocity: Vec3::ZERO,
			fly_mode: false,
			swimming: false,
			on_ground: false,
			eye_height: STANDING_EYE,
		}
	}

	pub fn eye_position(&self) -> Vec3 {
		self.feet + Vec3::Y * self.eye_height
	}

	pub fn update(&mut self, input: &Input, camera: &Camera, world: &mut impl PlayerWorld, dt: f32) {
		let crouching = input.held(KeyCode::ControlLeft);
		let target_eye = if crouching && !self.fly_mode { CROUCHING_EYE } else { STANDING_EYE };
		self.eye_height += (target_eye - self.eye_height) * (1.0 - (-12.0 * dt).exp());

		let forward_flat = Vec3::new(camera.forward().x, 0.0, camera.forward().z).normalize_or_zero();
		let right = camera.right();
		let mut wish = Vec3::ZERO;
		if input.held(KeyCode::KeyW) {
			wish += forward_flat;
		}
		if input.held(KeyCode::KeyS) {
			wish -= forward_flat;
		}
		if input.held(KeyCode::KeyD) {
			wish += right;
		}
		if input.held(KeyCode::KeyA) {
			wish -= right;
		}

		let water_depth = world.water_depth(Vec2::new(self.feet.x, self.feet.z));
		self.swimming = !self.fly_mode && water_depth > SWIM_DEPTH;

		let sprinting = input.held(KeyCode::ShiftLeft);
		if self.fly_mode {
			self.fly(input, camera, wish, sprinting, dt);
		} else if self.swimming {
			self.swim(input, camera, wish, world, dt);
		} else {
			self.walk(input, wish, sprinting, crouching, water_depth, world, dt);
		}

		let new_ground = world.sand_height(Vec2::new(self.feet.x, self.feet.z));
		if !self.fly_mode && self.feet.y < new_ground {
			self.feet.y = new_ground;
			self.velocity.y = self.velocity.y.max(0.0);
			self.on_ground = true;
		}
	}

	/// Moves the feet by `step` as far as rocks allow. True when they ended on a rock.
	fn collide(&mut self, world: &mut impl PlayerWorld, step: Vec3, dt: f32) -> bool {
		let height = self.eye_height + HEAD;
		let (free, on_rock) = world.move_capsule(self.feet, step, RADIUS, height, dt);
		self.feet += free;
		// What a rock took off the way is taken off the speed too, so nobody keeps pressing into it.
		if dt > 0.0 {
			let lost = (step - free) / dt;
			if lost.x.abs() > 1e-4 {
				self.velocity.x -= lost.x.clamp(self.velocity.x.min(0.0), self.velocity.x.max(0.0));
			}
			if lost.z.abs() > 1e-4 {
				self.velocity.z -= lost.z.clamp(self.velocity.z.min(0.0), self.velocity.z.max(0.0));
			}
		}
		on_rock
	}

	fn fly(&mut self, input: &Input, camera: &Camera, wish: Vec3, sprinting: bool, dt: f32) {
		let speed = if sprinting { 24.0 } else { 8.0 };
		let mut direction = Vec3::ZERO;
		if wish != Vec3::ZERO {
			let forward = camera.forward();
			let forward_amount = wish.dot(Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero());
			direction = camera.right() * wish.dot(camera.right()) + forward * forward_amount;
		}
		if input.held(KeyCode::Space) {
			direction.y += 1.0;
		}
		if input.held(KeyCode::ControlLeft) {
			direction.y -= 1.0;
		}
		self.velocity = direction.normalize_or_zero() * speed;
		self.feet += self.velocity * dt;
	}

	fn swim(&mut self, input: &Input, camera: &Camera, wish: Vec3, world: &mut impl PlayerWorld, dt: f32) {
		let mut direction = Vec3::ZERO;
		if wish != Vec3::ZERO {
			let forward = camera.forward();
			let flat = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
			direction = camera.right() * wish.dot(camera.right()) + forward * wish.dot(flat);
		}
		if input.held(KeyCode::Space) {
			direction.y += 1.0;
		}
		if input.held(KeyCode::ControlLeft) {
			direction.y -= 1.0;
		}
		let target_velocity = direction.normalize_or_zero() * 2.2;
		self.velocity += (target_velocity - self.velocity) * (1.0 - (-3.0 * dt).exp());
		self.collide(world, self.velocity * dt, dt);

		// Keep the head able to break the surface but not float away from it.
		let point = Vec2::new(self.feet.x, self.feet.z);
		if let Some(surface) = world.water_surface(point) {
			self.feet.y = self.feet.y.min(surface - self.eye_height + 0.55);
		}
		self.on_ground = false;
	}

	fn walk(
		&mut self,
		input: &Input,
		wish: Vec3,
		sprinting: bool,
		crouching: bool,
		water_depth: f32,
		world: &mut impl PlayerWorld,
		dt: f32,
	) {
		let mut speed = if sprinting { 6.0 } else { 3.2 };
		if crouching {
			speed = 1.6;
		}
		speed *= 1.0 - 0.45 * (water_depth / SWIM_DEPTH).clamp(0.0, 1.0);
		let target = wish.normalize_or_zero() * speed;
		let control = if self.on_ground { 12.0 } else { 2.0 };
		let blend = 1.0 - (-control * dt).exp();
		self.velocity.x += (target.x - self.velocity.x) * blend;
		self.velocity.z += (target.z - self.velocity.z) * blend;

		if self.on_ground && input.held(KeyCode::Space) {
			self.velocity.y = 4.2;
			self.on_ground = false;
		}
		self.velocity.y -= GRAVITY * dt;

		// Sand steeper than a step stops the walk, one axis at a time so the player slides along it.
		let mut step = Vec3::new(self.velocity.x, 0.0, self.velocity.z) * dt;
		let current_ground = world.sand_height(Vec2::new(self.feet.x, self.feet.z));
		for axis in [Vec3::X, Vec3::Z] {
			let candidate = self.feet + step * axis;
			let candidate_ground = world.sand_height(Vec2::new(candidate.x, candidate.z));
			let climb = candidate_ground - self.feet.y.max(current_ground);
			if climb >= STEP_HEIGHT {
				step *= Vec3::ONE - axis;
				self.velocity *= Vec3::new(1.0 - axis.x, 1.0, 1.0 - axis.z);
			}
		}

		// On the ground the feet follow the sand down a slope rather than leaving it at every step.
		step.y = self.velocity.y * dt;
		if self.on_ground && self.velocity.y <= 0.0 {
			let below = world.sand_height(Vec2::new(self.feet.x + step.x, self.feet.z + step.z));
			let drop = self.feet.y - below;
			if drop > 0.0 && drop < SNAP {
				step.y = -drop;
				self.velocity.y = 0.0;
			}
		}
		let on_rock = self.collide(world, step, dt);
		self.on_ground = on_rock;
		if on_rock {
			self.velocity.y = self.velocity.y.max(0.0);
		}
	}
}
