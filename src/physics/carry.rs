// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Carry.ts

//! Holding a body in mid-air with an arm of limited strength: a critically damped spring that
//! gets softer with mass, so a pebble sticks to the hand while a forty kilo stone follows with
//! delay and sways. Forces stay physical, therefore a held stone still presses into sand, leans
//! against rocks and displaces water.

use glam::{DQuat, DVec3};

use super::math::{clamp, smoothstep, spin_between};
use super::rigid::Rigid;
use super::GRAVITY;

/// Heavier bodies cannot be lifted, kg; they can still be dragged or rolled.
pub const MAX_MASS: f64 = 80.0;
/// Heavier bodies cannot be taken at all, kg. About the most that `DRAG_PULL` still drags or
/// rolls over damp sand. Dry sand holds twice as hard, so there the limit is about half of that:
/// a heavier stone gets stuck and the hands slip off after a while.
pub const DRAG_MASS: f64 = 150.0;
/// Horizontal pull and highest lift on a body too heavy to carry, N.
const DRAG_PULL: f64 = 650.0;
const DRAG_LIFT: f64 = 700.0;
/// Strongest pull in newtons.
const STRENGTH: f64 = 1100.0;
/// Downward push, N, of someone who leans on a stone to press it into the sand on purpose.
const LEAN: f64 = 600.0;
/// Let go when the body hangs back this far (metres) for `PATIENCE` seconds.
const REACH: f64 = 1.4;
const PATIENCE: f64 = 0.6;

/// God mode (the panel's "lift any weight"): arms without limit of strength, but a rock stays a
/// rock. Every loose body can be lifted, carried and thrown, and it answers the hand with its own
/// weight: up to MAX_MASS as it does anyone's, beyond that as a load of `god_feel(mass)` would,
/// slower and swaying more the heavier it is. Through a small power of the mass, so that a
/// boulder of fifteen tonnes still follows the hand within a second.
const GOD_HEAVY: f64 = 0.22;
/// A body as light as this one leaves a god's hand as fast as a stone can; heavier ones slower.
const GOD_THROW: f64 = 4.0;

/// Mass in kg whose arm a body of `mass` kg has in god mode.
pub fn god_feel(mass: f64) -> f64 {
	if mass <= MAX_MASS {
		mass
	} else {
		MAX_MASS * (mass / MAX_MASS).powf(GOD_HEAVY)
	}
}

/// Fastest throw in god mode, m/s: 10 m/s up to MAX_MASS, about 7.5 m/s for a tonne.
pub fn god_throw(mass: f64) -> f64 {
	throw_limit(mass.min(GOD_THROW)) * (mass.max(MAX_MASS) / MAX_MASS).powf(-GOD_HEAVY / 2.0)
}

/// Fastest throw in m/s, with or without god mode.
pub fn throw_limit_of(mass: f64, god: bool) -> f64 {
	if god {
		god_throw(mass)
	} else {
		throw_limit(mass)
	}
}

/// Natural frequency of the arm in Hz for a load.
fn arm_frequency(mass: f64) -> f64 {
	4.6 / (1.0 + mass / 13.0).powf(0.6)
}

/// Damping ratio: light things stop dead, heavy ones overshoot a little.
fn arm_damping(mass: f64) -> f64 {
	1.0 - 0.3 * clamp(mass / 45.0, 0.0, 1.0)
}

/// Fastest throw in m/s: limited by the arm for light things, by the work one can do for heavy ones.
pub fn throw_limit(mass: f64) -> f64 {
	16.0f64.min(((2.0 * 260.0) / (mass + 0.9)).sqrt())
}

#[derive(Default)]
pub struct Carry {
	/// The held body.
	pub body: Option<usize>,
	/// No limit of strength, see `god_feel`.
	pub god: bool,
	/// Grabbed point in body axes.
	grip: DVec3,
	attitude: DQuat,
	target: DVec3,
	target_velocity: DVec3,
	fresh: DVec3,
	yaw: f64,
	pitch: f64,
	hung: f64,
	/// 0..1: how hard the hands pull at a body that does not follow.
	pub strain: f64,
	/// How deep the hands mean to press the body into the sand, metres below the undisturbed
	/// surface; 0 when they only carry it.
	press: f64,
	/// Level of the undisturbed sand under the body while it is pressed in, followed smoothly.
	ground: Option<f64>,
	has_target: bool,
	updated: bool,
	/// Horizontal unit vector to the right of the person who carries, axis for pitch.
	pub right: DVec3,
}

impl Carry {
	pub fn new() -> Self {
		Self { attitude: DQuat::IDENTITY, right: DVec3::X, ..Self::default() }
	}

	/// `point` in world space.
	pub fn take(&mut self, b: &Rigid, point: DVec3) {
		let offset = point - b.p;
		let far = (offset.length() / b.shape.radius.max(1e-3)).max(1.0);
		self.grip = b.r.transpose() * offset / far;
		self.attitude = b.q;
		self.body = Some(b.id);
		self.yaw = 0.0;
		self.pitch = 0.0;
		self.hung = 0.0;
		self.strain = 0.0;
		self.press = 0.0;
		self.ground = None;
		self.target = point;
		self.target_velocity = DVec3::ZERO;
		self.has_target = false;
	}

	/// Where the grabbed point should go; angles count from the moment of grabbing.
	pub fn aim(&mut self, target: DVec3, yaw: f64, pitch: f64, press: f64) {
		self.fresh = target;
		self.yaw = yaw;
		self.pitch = pitch;
		self.press = press.max(0.0);
		self.updated = true;
	}

	/// Once per frame before the sub-steps.
	pub fn begin_frame(&mut self, dt: f64) {
		if !self.updated || dt <= 0.0 {
			self.target_velocity = DVec3::ZERO;
			return;
		}
		self.updated = false;
		let speed = if self.has_target { (self.fresh - self.target) / dt } else { DVec3::ZERO };
		// Hand input is jerky; a little smoothing avoids kicks.
		self.target_velocity = self.target_velocity * 0.35 + speed.clamp(DVec3::splat(-14.0), DVec3::splat(14.0)) * 0.65;
		self.target = self.fresh;
		self.has_target = true;
	}

	pub fn release(&mut self) -> Option<usize> {
		self.strain = 0.0;
		self.press = 0.0;
		self.ground = None;
		self.body.take()
	}

	/// Moves the strain towards `goal` over a step of length h; close to slipping counts fully.
	fn strained(&mut self, goal: f64, h: f64) {
		let want = goal.max(self.hung / PATIENCE);
		self.strain += (clamp(want, 0.0, 1.0) - self.strain) * (1.0 - (-h / 0.18).exp());
	}

	/// Adds force and torque for a step of length h. `left` is the time until the end of the
	/// frame: the target is where the grip should be then. Returns false when the body got stuck
	/// and slipped out of the hands.
	pub fn pull(&mut self, b: &Rigid, h: f64, left: f64, force: &mut DVec3, torque: &mut DVec3) -> bool {
		if b.mass > MAX_MASS && !self.god {
			return self.drag(b, h, left, force, torque);
		}
		let m = b.mass + b.virtual_mass;
		// In god mode the arm has the spring of a lighter load and forces as large as it takes.
		let feel = if self.god { god_feel(b.mass) } else { b.mass };
		let (p, v, w) = (b.p, b.v, b.w);

		// Attitude first: the wanted centre depends on it.
		let up = DQuat::from_axis_angle(DVec3::Y, self.yaw);
		let (sy, cy) = self.yaw.sin_cos();
		let axis = DVec3::new(self.right.x * cy + self.right.z * sy, 0.0, -self.right.x * sy + self.right.z * cy);
		let tilt = if axis.length_squared() > 1e-12 { DQuat::from_axis_angle(axis.normalize(), self.pitch) } else { DQuat::IDENTITY };
		let want = tilt * up * self.attitude;
		let error = spin_between(b.q, want, 1.0);
		let turn = 2.0 * std::f64::consts::PI * (3.6 / (1.0 + feel / 16.0).sqrt());
		let den = 1.0 / (1.0 + 2.0 * 0.85 * turn * h + turn * turn * h * h);
		// Moment of inertia along the correction, good enough for compact bodies.
		let inertia = 3.0 / (b.inverse.x_axis.x + b.inverse.y_axis.y + b.inverse.z_axis.z);
		let mut t = inertia * ((w + error * (h * turn * turn)) * den - w) / h;
		let most = if self.god { f64::INFINITY } else { 14.0 + 2.2 * b.mass };
		let length = t.length();
		if length > most {
			t *= most / length;
		}

		// The centre has to be where the grip, seen from the present attitude, meets the target.
		let g = b.r * self.grip;
		let target_velocity = self.target_velocity;
		let mut e = self.target - target_velocity * left - g - p;
		// Pressed in on purpose, the depth counts from the sand as it lies around the body, not from its own print.
		let leaning = if b.patch.known() { clamp(self.press / 0.02, 0.0, 1.0) } else { 0.0 };
		if leaning > 0.0 {
			let level = b.patch.free(p.x, p.z);
			let ground = match self.ground {
				None => level,
				// Along the slope at once, towards the estimate slowly.
				Some(ground) => {
					ground + (b.patch.base_x * v.x + b.patch.base_z * v.z) * h + (level - ground) * (1.0 - (-h / 0.3).exp())
				}
			};
			self.ground = Some(ground);
			e.y = e.y.min(ground - self.press - p.y - b.lowest());
		} else {
			self.ground = None;
		}
		let far = e.length();
		self.hung = if far > REACH { self.hung + h } else { 0.0 };
		// A stone that lags far behind the hand is stuck somewhere.
		self.strained((far - 0.35) / (REACH - 0.35), h);

		let f = 2.0 * std::f64::consts::PI * arm_frequency(feel);
		let d = 2.0 * arm_damping(feel) * f;
		let k = 1.0 / (1.0 + d * h + f * f * h * h);
		// Far away targets pull no harder than near ones, otherwise the body whips through.
		let reel = if far > 0.9 { 0.9 / far } else { 1.0 };
		let mut pull = m * ((v + (f * f * (e * reel + target_velocity * h) + target_velocity * d) * h) * k - v) / h;
		// Inertia of the load tilts it against the movement before the hands correct that.
		let sway = 0.22;
		t += g.cross(pull) * sway;

		// The arm also carries the weight and works against buoyancy and drag.
		pull.x -= b.lift.x + b.drag.x * 0.7;
		pull.z -= b.lift.z + b.drag.z * 0.7;
		pull.y += b.mass * GRAVITY - b.lift.y;
		// Pressing something into the ground is harder than lifting it, unless one leans on it on
		// purpose: then the arms let the weight work and push as hard as it takes until the body is
		// as deep as they mean. A pebble takes a finger, not a body's weight.
		let lean = leaning * LEAN * (b.shape.mean_radius / 0.1).powi(2).min(1.0);
		if lean > 0.0 && e.y < 0.0 {
			pull.y -= smoothstep(0.0, 0.015, -e.y) * (1.0 - smoothstep(0.15, 0.4, -v.y)) * (b.mass * GRAVITY + lean);
		}
		let press = 60.0 + 0.6 * b.mass * GRAVITY + lean;
		if b.load > 0.0 && pull.y < -press {
			pull.y = -press;
		}
		let strength = if self.god { f64::INFINITY } else { STRENGTH.min(170.0 + 75.0 * b.mass) + lean };
		let total = pull.length();
		if total > strength {
			pull *= strength / total;
		}
		*force += pull;
		*torque += t;
		// A god's hands do not slip: a boulder that lags behind a quick turn is brought along, not dropped.
		self.god || self.hung < PATIENCE
	}

	/// A body too heavy to lift: the hands pull at the grip with the strength of a person leaning
	/// back and raise that side at most a little. Whether it slides, rolls or stays is up to the
	/// sand and its shape; nothing holds its attitude.
	fn drag(&mut self, b: &Rigid, h: f64, left: f64, force: &mut DVec3, torque: &mut DVec3) -> bool {
		let g = b.r * self.grip;
		let e = self.target - self.target_velocity * left - g - b.p;
		self.hung = if e.length() > REACH { self.hung + h } else { 0.0 };
		// Velocity of the grip itself.
		let u = b.v + b.w.cross(g);
		// Stiff enough to start a body that gives way, damped so that it does not jerk.
		let (k, c) = (2500.0, 900.0);
		let mut fx = k * e.x + c * (self.target_velocity.x - u.x);
		let mut fz = k * e.z + c * (self.target_velocity.z - u.z);
		let fy = clamp(k * e.y + c * (self.target_velocity.y - u.y), -0.3 * DRAG_PULL, DRAG_LIFT.min(0.45 * b.mass * GRAVITY));
		let side = fx.hypot(fz);
		if side > DRAG_PULL {
			fx *= DRAG_PULL / side;
			fz *= DRAG_PULL / side;
		}
		let pull = DVec3::new(fx, fy, fz);
		*force += pull;
		*torque += g.cross(pull);
		// Pulling with most of the strength while the grip hardly moves: the stone is stuck.
		let pulling = clamp((side / DRAG_PULL - 0.55) / 0.4, 0.0, 1.0);
		let moving = clamp((u.x.hypot(u.z) - 0.06) / 0.2, 0.0, 1.0);
		self.strained(pulling * (1.0 - moving), h);
		self.hung < PATIENCE
	}
}
