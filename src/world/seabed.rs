//! Irregular shallow seabed: a gently steepening shelf with broken sand bars, troughs and
//! low-frequency undulation. Continues the beach slope smoothly across the waterline.

use glam::Vec2;

use super::noise::Noise;

/// Maximum depth (m) the shelf approaches far from the island.
pub const SHELF_DEPTH: f32 = 3.8;
/// Slope of the submerged shoreface beyond the swash zone.
const SHOREFACE_SLOPE: f32 = 0.095;

pub struct Seabed {
	bar_noise: Noise,
	trough_noise: Noise,
	shelf_noise: Noise,
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

impl Seabed {
	pub fn new(seed: u32) -> Self {
		Self {
			bar_noise: Noise::new(seed ^ 0x3333),
			trough_noise: Noise::new(seed ^ 0x7777),
			shelf_noise: Noise::new(seed ^ 0x8888),
		}
	}

	/// Seabed height (m, negative) at `offshore` metres seaward of the waterline.
	/// `slope` is the beach slope at the shoreline so the surface has no kink at the waterline.
	pub fn height(&self, point: Vec2, offshore: f32, slope: f32) -> f32 {
		// Soft floor: the shelf flattens out near 4 m. Deeper water destabilises the explicit
		// shallow-water solver (CFL) at the domain edge.
		// Foreshore: the beach slope continues smoothly below the waterline and steepens to the
		// submerged shoreface slope within a few metres.
		let shoreface = offshore * smoothstep(0.0, 5.0, offshore);
		let raw_shelf = slope * offshore + (SHOREFACE_SLOPE - slope) * shoreface + 0.0011 * offshore * offshore;
		let shelf = SHELF_DEPTH * (raw_shelf / SHELF_DEPTH).tanh();

		// Two bar systems whose distance from shore wanders alongshore and breaks into segments.
		let wander = self.bar_noise.fbm(point * 0.05, 2);
		let inner_centre = 7.5 + 3.0 * wander;
		let inner_segments = 0.5 + 0.5 * self.bar_noise.fbm(point * 0.09 + Vec2::splat(13.0), 2);
		let inner = 0.15 * inner_segments * (-((offshore - inner_centre) / 2.6).powi(2)).exp();

		let outer_centre = 19.0 + 4.5 * self.trough_noise.fbm(point * 0.04, 2);
		let outer_segments = 0.5 + 0.5 * self.trough_noise.fbm(point * 0.07 + Vec2::splat(7.0), 2);
		let outer = 0.28 * outer_segments * (-((offshore - outer_centre) / 3.4).powi(2)).exp();

		// A shallow trough just shoreward of the inner bar.
		let trough_centre = inner_centre - 4.2;
		let trough = -0.10 * inner_segments * (-((offshore - trough_centre) / 1.9).powi(2)).exp();

		let undulation = 0.30 * self.shelf_noise.fbm(point * 0.032, 3) * smoothstep(2.0, 14.0, offshore);
		-shelf + (inner + outer + trough) * smoothstep(0.5, 4.0, offshore) + undulation
	}
}
