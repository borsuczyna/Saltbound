//! What the water does to the player: drag of the current on the submerged part of the body, the
//! pressure gradient of a sloping wave, buoyancy that takes weight off the feet, and the footing
//! that decides whether the feet hold or the water carries the player along.
//!
//! swash's visitor (`src/app/controls/Walker.ts`) slows wading and lets the water carry a swimmer
//! (both ported in `player.rs`), but never pushes a wader. The push follows the water forces on
//! stones (`water_forces.rs`): quadratic drag with the logarithmic profile of the current over the
//! bed, and the pressure field that accelerates the water itself (inertia coefficient 1.5).
//!
//! The feet hold until the force exceeds the footing: friction of the soles on wet sand, or the
//! moment that topples a person whose weight stands half a foot behind the line of the push,
//! whichever gives first. That reproduces the stability limit of people in floods (Abt et al.
//! 1989, Jonkman & Penning-Rowsell 2008): adults lose their footing at depth times velocity of
//! about 0.6 to 1 m^2/s. Beyond it the player slides along with kinetic friction.

use glam::Vec2;

use super::water_forces::{near_bed, WATER_DENSITY};

/// kg, an adult with full lungs: almost exactly as dense as sea water.
pub const BODY_MASS: f32 = 75.0;
const GRAVITY: f32 = 9.81;
const RHO: f32 = WATER_DENSITY as f32;

/// The upright body from the soles up: top of each part (m), width it shows to the current (m)
/// and horizontal cross-section (m^2). Legs 0.026 m^3, torso 0.044 m^3, head 0.005 m^3.
const PARTS: [(f32, f32, f32); 3] = [(0.85, 0.30, 0.0306), (1.50, 0.40, 0.068), (1.80, 0.18, 0.017)];
const STATURE: f32 = 1.80;
/// Drag coefficient of limbs and trunk at the Reynolds numbers of the surf (about 1e5).
const DRAG: f32 = 1.1;
/// Extra drag at the front of a bore: the surge of a breaking wave hits about twice as hard as a
/// steady current of the same speed.
const BORE: f32 = 1.0;
/// Rate of rise of the surface (m/s) over which a bore front counts fully.
const BORE_RISE: (f32, f32) = (0.2, 1.0);
/// Added mass of the displaced water and the inertia coefficient that goes with it.
const ADDED: f32 = 0.5;
/// Friction of soles on wet sand, and the lever of the weight against toppling (half a foot).
const SOLE_FRICTION: f32 = 0.5;
const BRACE: f32 = 0.13;
/// Sliding friction compared with the friction that holds.
const KINETIC: f32 = 0.8;
/// The feet give a little before they slip: speed at the edge of the footing, m/s.
const CREEP: f32 = 0.25;
/// Rate at which the feet catch up with that give, 1/s.
const SETTLE: f32 = 6.0;
/// Limits that keep it playable whatever the solver delivers.
const MAX_FORCE: f32 = 1500.0;
const MAX_SLOPE: f32 = 1.0;
const MAX_DRIFT: f32 = 6.0;

/// The water at the player's feet.
#[derive(Clone, Copy, Debug, Default)]
pub struct WaterSample {
	/// Depth over the ground, m.
	pub depth: f32,
	/// Depth-averaged velocity of the current, m/s (x, z).
	pub velocity: Vec2,
	/// Gradient of the water surface (d level / dx, d level / dz).
	pub slope: Vec2,
	/// How fast the surface rises, m/s: high at the front of a bore.
	pub rise: f32,
}

/// The part of the body under water.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Immersion {
	/// Projected area facing the current, each slice weighted with the square of the velocity
	/// profile there, m^2.
	pub area: f32,
	/// Displaced water, m^3.
	pub volume: f32,
	/// Height up to which the body is wet, m.
	pub height: f32,
}

/// Part of the body that `depth` m of water covers.
pub fn immersion(depth: f32) -> Immersion {
	const SLICES: usize = 12;
	let height = depth.clamp(0.0, STATURE);
	if height <= 0.0 {
		return Immersion::default();
	}
	let slice = height / SLICES as f32;
	let (mut area, mut volume) = (0.0, 0.0);
	for i in 0..SLICES {
		let z = (i as f32 + 0.5) * slice;
		let (_, width, section) = PARTS.iter().copied().find(|part| z < part.0).unwrap_or(PARTS[2]);
		let profile = near_bed(z as f64, depth as f64).min(1.0) as f32;
		area += width * profile * profile * slice;
		volume += section * slice;
	}
	Immersion { area, volume, height }
}

/// Horizontal force of the water on a body that moves at `body` m/s, N.
pub fn water_force(sample: &WaterSample, body: Vec2, wet: &Immersion) -> Vec2 {
	if wet.height <= 0.0 {
		return Vec2::ZERO;
	}
	let relative = sample.velocity - body;
	let front = smoothstep(BORE_RISE.0, BORE_RISE.1, sample.rise);
	let drag = 0.5 * RHO * DRAG * (1.0 + BORE * front) * wet.area * relative.length() * relative;
	let pressure = -RHO * GRAVITY * wet.volume * (1.0 + ADDED) * sample.slope.clamp_length_max(MAX_SLOPE);
	(drag + pressure).clamp_length_max(MAX_FORCE)
}

/// Horizontal force the feet hold before they give way, N: weight less buoyancy, times the
/// smaller of sole friction and the toppling lever over the height of the push.
pub fn footing(wet: &Immersion) -> f32 {
	let load = (BODY_MASS * GRAVITY - RHO * GRAVITY * wet.volume).max(0.0);
	let lever = BRACE / (0.5 * wet.height).max(0.05);
	load * SOLE_FRICTION.min(lever)
}

/// The motion the water gives the player on top of walking.
#[derive(Clone, Copy, Debug, Default)]
pub struct WaterPush {
	/// Velocity the water added to the body, m/s (x, z).
	pub drift: Vec2,
	/// Last force of the water, N.
	pub force: Vec2,
	/// What the feet held against it, N.
	pub footing: f32,
}

impl WaterPush {
	/// Share of the footing the water uses: at 1 and above the feet slip.
	pub fn strain(&self) -> f32 {
		self.force.length() / self.footing.max(1.0)
	}

	/// 0 in control of the legs .. 1 swept along by the water.
	pub fn swept(&self) -> f32 {
		smoothstep(0.2, 1.2, self.drift.length())
	}

	pub fn clear(&mut self) {
		*self = Self::default();
	}

	/// One step of the push on a body walking at `own` m/s. `grounded`: the feet are on sand or
	/// rock; otherwise nothing holds the body and the water moves it freely.
	pub fn wade(&mut self, sample: &WaterSample, own: Vec2, grounded: bool, dt: f32) {
		let wet = immersion(sample.depth);
		let mass = BODY_MASS + ADDED * RHO * wet.volume;
		let body = own + self.drift;
		let mut force = water_force(sample, body, &wet);
		// Quadratic drag changes fast with the speed: damp it implicitly, as for stones.
		let relative = (sample.velocity - body).length();
		if relative > 1e-3 {
			let rate = 2.0 * force.length() / (relative * mass);
			force /= 1.0 + rate * dt;
		}
		self.force = force;
		self.footing = footing(&wet);
		if !grounded {
			self.drift = (self.drift + force / mass * dt).clamp_length_max(MAX_DRIFT);
			return;
		}

		let strain = self.strain();
		let creep = force.normalize_or_zero() * CREEP * strain.min(1.0).powi(2);
		let slipping = strain > 1.0 || self.drift.length() > CREEP + 0.05;
		if !slipping {
			self.drift += (creep - self.drift) * (1.0 - (-SETTLE * dt).exp());
			return;
		}
		let way = self.drift.try_normalize().unwrap_or_else(|| force.normalize_or_zero());
		let next = self.drift + (force - way * KINETIC * self.footing) / mass * dt;
		// Friction stops a slide, it never turns it round.
		self.drift = if next.dot(way) < 0.0 && strain <= 1.0 { creep } else { next.clamp_length_max(MAX_DRIFT) };
	}
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Seconds of standing in a current; returns how far the water carried the feet.
	fn stand_in(sample: WaterSample, seconds: f32) -> f32 {
		let mut push = WaterPush::default();
		let dt = 1.0 / 60.0;
		let mut moved = 0.0;
		for _ in 0..(seconds / dt) as usize {
			push.wade(&sample, Vec2::ZERO, true, dt);
			moved += push.drift.x * dt;
		}
		moved
	}

	fn stand(depth: f32, speed: f32, seconds: f32) -> f32 {
		stand_in(WaterSample { depth, velocity: Vec2::new(speed, 0.0), ..Default::default() }, seconds)
	}

	#[test]
	fn a_person_weighs_about_as_much_as_the_water_it_displaces() {
		let whole = immersion(STATURE);
		assert!((whole.volume * RHO - BODY_MASS).abs() < 3.0, "{}", whole.volume * RHO);
		assert!(footing(&immersion(0.0)) > 350.0);
		assert!(footing(&immersion(1.3)) < 0.35 * footing(&immersion(0.0)));
	}

	#[test]
	fn a_knee_deep_current_of_one_metre_per_second_is_held() {
		let moved = stand(0.4, 1.0, 3.0);
		assert!(moved > 0.0 && moved < 0.3, "moved {moved} m");
	}

	#[test]
	fn a_breaking_wave_knocks_a_knee_deep_wader_along() {
		let bore = WaterSample { depth: 0.4, velocity: Vec2::new(2.0, 0.0), rise: 1.0, ..Default::default() };
		let moved = stand_in(bore, 1.0);
		assert!(moved > 0.3, "moved {moved} m");
	}

	#[test]
	fn a_waist_deep_rip_sweeps_the_player_along() {
		let moved = stand(1.0, 1.5, 3.0);
		assert!(moved > 1.0, "moved {moved} m");
	}

	#[test]
	fn a_bore_front_shoves_where_a_steady_current_does_not() {
		let steady = WaterSample { depth: 0.5, velocity: Vec2::new(1.5, 0.0), ..Default::default() };
		let bore = WaterSample { rise: 1.2, ..steady };
		let wet = immersion(0.5);
		assert!(water_force(&steady, Vec2::ZERO, &wet).x < footing(&wet));
		assert!(water_force(&bore, Vec2::ZERO, &wet).x > footing(&wet));
	}

	#[test]
	fn the_drift_never_outruns_the_water() {
		let sample = WaterSample { depth: 1.2, velocity: Vec2::new(2.0, 0.0), ..Default::default() };
		let mut push = WaterPush::default();
		for _ in 0..600 {
			push.wade(&sample, Vec2::ZERO, false, 1.0 / 60.0);
		}
		assert!(push.drift.x > 1.6 && push.drift.x <= 2.01, "{:?}", push.drift);
	}

	#[test]
	fn backwash_pulls_seawards_and_stops_on_dry_sand() {
		let mut push = WaterPush::default();
		let backwash = WaterSample { depth: 0.6, velocity: Vec2::new(-2.5, 0.0), ..Default::default() };
		for _ in 0..60 {
			push.wade(&backwash, Vec2::ZERO, true, 1.0 / 60.0);
		}
		assert!(push.drift.x < -0.3, "{:?}", push.drift);
		for _ in 0..90 {
			push.wade(&WaterSample::default(), Vec2::ZERO, true, 1.0 / 60.0);
		}
		assert!(push.drift.length() < 1e-3, "{:?}", push.drift);
	}
}
