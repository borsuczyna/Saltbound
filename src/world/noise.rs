//! Deterministic gradient noise and fractal helpers.

use glam::Vec2;

/// Seeded 2D gradient noise generator.
#[derive(Clone, Copy)]
pub struct Noise {
	seed: u32,
}

fn hash(mut value: u32) -> u32 {
	value ^= value >> 16;
	value = value.wrapping_mul(0x7feb_352d);
	value ^= value >> 15;
	value = value.wrapping_mul(0x846c_a68b);
	value ^ (value >> 16)
}

impl Noise {
	pub fn new(seed: u32) -> Self {
		Self { seed: hash(seed.wrapping_add(0x9e37_79b9)) }
	}

	fn gradient(&self, cell_x: i32, cell_y: i32) -> Vec2 {
		let mixed = hash(
			self.seed ^ hash(cell_x as u32).wrapping_add(hash((cell_y as u32).wrapping_mul(0x85eb_ca6b))),
		);
		let angle = mixed as f32 * (std::f32::consts::TAU / u32::MAX as f32);
		Vec2::new(angle.cos(), angle.sin())
	}

	/// Gradient noise in roughly [-1, 1].
	pub fn sample(&self, point: Vec2) -> f32 {
		let cell = point.floor();
		let local = point - cell;
		let (cell_x, cell_y) = (cell.x as i32, cell.y as i32);
		let fade = local * local * local * (local * (local * 6.0 - 15.0) + 10.0);

		let corner = |dx: i32, dy: i32| {
			self.gradient(cell_x + dx, cell_y + dy).dot(local - Vec2::new(dx as f32, dy as f32))
		};
		let bottom = corner(0, 0) + fade.x * (corner(1, 0) - corner(0, 0));
		let top = corner(0, 1) + fade.x * (corner(1, 1) - corner(0, 1));
		(bottom + fade.y * (top - bottom)) * 1.4
	}

	/// Fractal Brownian motion, normalized to roughly [-1, 1].
	pub fn fbm(&self, point: Vec2, octaves: u32) -> f32 {
		let mut sum = 0.0;
		let mut amplitude = 0.5;
		let mut frequency = 1.0;
		let mut total = 0.0;
		for octave in 0..octaves {
			let offset = Vec2::splat(17.3 * octave as f32);
			sum += amplitude * self.sample(point * frequency + offset);
			total += amplitude;
			amplitude *= 0.5;
			frequency *= 2.03;
		}
		sum / total
	}

	/// Ridged noise in [0, 1]: sharp crests, useful for dune lines.
	pub fn ridged(&self, point: Vec2, octaves: u32) -> f32 {
		let mut sum = 0.0;
		let mut amplitude = 0.5;
		let mut frequency = 1.0;
		let mut total = 0.0;
		for octave in 0..octaves {
			let offset = Vec2::splat(31.7 * octave as f32);
			let value = 1.0 - self.sample(point * frequency + offset).abs();
			sum += amplitude * value * value;
			total += amplitude;
			amplitude *= 0.5;
			frequency *= 2.1;
		}
		sum / total
	}
}
