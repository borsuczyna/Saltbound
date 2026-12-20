//! Organic coastline: a signed distance to the waterline (positive inland) built from a
//! low-frequency angular outline, a gentle domain warp and a spatially varying beach slope.

use glam::Vec2;

use super::noise::Noise;

/// Direction (from the island centre) of the wide spawn beach facing the open sea.
pub const SPAWN_DIRECTION: Vec2 = Vec2::new(-0.8, 0.6);

/// Number of angular harmonics shaping the outline.
const HARMONICS: usize = 5;

pub struct Coast {
	outline_noise: Noise,
	warp_noise: Noise,
	slope_noise: Noise,
	radius: f32,
	phases: [f32; HARMONICS],
	amplitudes: [f32; HARMONICS],
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

impl Coast {
	pub fn new(seed: u32, radius: f32) -> Self {
		let phase_noise = Noise::new(seed ^ 0x5a5a);
		let mut phases = [0.0; HARMONICS];
		let mut amplitudes = [0.0; HARMONICS];
		for index in 0..HARMONICS {
			let probe = Vec2::new(index as f32 * 3.7 + 0.31, 1.9);
			phases[index] = phase_noise.sample(probe) * std::f32::consts::PI;
			// Lower harmonics carry more of the outline energy: lobes and bays, not scallops.
			let order = (index + 1) as f32;
			amplitudes[index] = 0.21 / order.powf(1.1);
		}
		Self {
			outline_noise: Noise::new(seed ^ 0x1111),
			warp_noise: Noise::new(seed ^ 0x4444),
			slope_noise: Noise::new(seed ^ 0x6666),
			radius,
			phases,
			amplitudes,
		}
	}

	/// Shoreline radius as a function of the polar angle.
	fn outline_radius(&self, angle: f32, warped: Vec2) -> f32 {
		// Angular terms fade out at the centre where the polar angle is undefined.
		let fade = smoothstep(2.0, 12.0, warped.length());
		let mut scale = 1.0;
		for index in 0..HARMONICS {
			let order = (index + 1) as f32;
			scale += fade * self.amplitudes[index] * (order * angle + self.phases[index]).cos();
		}
		scale += 0.13 * self.outline_noise.fbm(warped * 0.045, 3);
		// The spawn side bulges seaward, giving room for a wide beach.
		let facing = Vec2::new(angle.cos(), angle.sin()).dot(SPAWN_DIRECTION.normalize());
		scale += 0.16 * fade * smoothstep(0.2, 0.95, facing);
		self.radius * scale
	}

	/// Signed distance (m) to the waterline, positive on land. Not an exact metric: the
	/// gradient stays within roughly 0.75 to 1.3 which keeps beach slopes believable.
	pub fn shore_distance(&self, point: Vec2) -> f32 {
		let warp = Vec2::new(
			self.warp_noise.fbm(point * 0.021, 3),
			self.warp_noise.fbm(point * 0.021 + Vec2::splat(41.0), 3),
		) * 7.0;
		let warped = point + warp;
		let stretched = warped * Vec2::new(1.0, 1.12);
		let angle = stretched.y.atan2(stretched.x);
		self.outline_radius(angle, warped) - stretched.length()
	}

	/// Local beach slope (rise over run). The spawn side is wide and gentle.
	pub fn beach_slope(&self, point: Vec2) -> f32 {
		let variation = self.slope_noise.fbm(point * 0.028, 3);
		let base = 0.052 + 0.016 * variation;
		let direction = point.normalize_or_zero();
		let facing = direction.dot(SPAWN_DIRECTION.normalize());
		let spawn_lobe = smoothstep(0.55, 0.95, facing) * smoothstep(2.0, 12.0, point.length());
		base + (0.036 - base) * spawn_lobe
	}
}
