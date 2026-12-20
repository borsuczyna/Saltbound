//! CPU mirror of the GPU sand surface and water, refreshed by asynchronous readback of a window
//! around the player. Used for the player's footing, wading and swimming; lags the GPU by a
//! couple of frames.

use glam::Vec2;

use crate::physics::wading::WaterSample;

/// Water shallower than this has no current and no surface slope for the player, m.
const WET: f32 = 0.005;

pub struct HeightField {
	resolution: usize,
	domain_size: f32,
	/// Per-texel RGBA: height, moisture, disturbance, bedrock.
	texels: Vec<[f32; 4]>,
	/// Per-texel water, same layout as `texels`: depth, velocity x, velocity z (cell centred,
	/// m/s), level of the drawn surface.
	water: Vec<[f32; 4]>,
}

impl HeightField {
	pub fn new(resolution: usize, domain_size: f32, initial: Vec<[f32; 4]>) -> Self {
		let water = initial
			.iter()
			.map(|texel| {
				let depth = (-texel[0]).max(0.0);
				[depth, 0.0, 0.0, if depth > 0.0 { 0.0 } else { texel[0] }]
			})
			.collect();
		Self { resolution, domain_size, water, texels: initial }
	}

	pub fn resolution(&self) -> usize {
		self.resolution
	}

	/// Cell coordinates of the window origin that centres `window` cells around `point`.
	pub fn window_origin(&self, point: Vec2, window: usize) -> (usize, usize) {
		let scale = self.resolution as f32 / self.domain_size;
		let center = point * scale + Vec2::splat(self.resolution as f32 * 0.5);
		let max_origin = (self.resolution - window) as f32;
		let origin = (center - Vec2::splat(window as f32 * 0.5)).clamp(Vec2::ZERO, Vec2::splat(max_origin));
		(origin.x as usize, origin.y as usize)
	}

	/// Overwrites a rectangular window of cells with freshly read-back GPU data.
	pub fn update_window(
		&mut self,
		origin: (usize, usize),
		size: usize,
		terrain: &[[f32; 4]],
		water: &[[f32; 4]],
	) {
		for row in 0..size {
			for column in 0..size {
				let target = (origin.1 + row) * self.resolution + origin.0 + column;
				self.texels[target] = terrain[row * size + column];
				self.water[target] = water[row * size + column];
			}
		}
	}

	fn bilinear(&self, point: Vec2, fetch: impl Fn(usize) -> f32) -> f32 {
		let scale = self.resolution as f32 / self.domain_size;
		let grid = point * scale + Vec2::splat(self.resolution as f32 * 0.5) - Vec2::splat(0.5);
		let max_index = (self.resolution - 1) as f32;
		let clamped = grid.clamp(Vec2::ZERO, Vec2::splat(max_index));
		let base = clamped.floor();
		let fraction = clamped - base;
		let (x0, y0) = (base.x as usize, base.y as usize);
		let x1 = (x0 + 1).min(self.resolution - 1);
		let y1 = (y0 + 1).min(self.resolution - 1);
		let at = |x: usize, y: usize| fetch(y * self.resolution + x);
		let bottom = at(x0, y0) * (1.0 - fraction.x) + at(x1, y0) * fraction.x;
		let top = at(x0, y1) * (1.0 - fraction.x) + at(x1, y1) * fraction.x;
		bottom * (1.0 - fraction.y) + top * fraction.y
	}

	/// Sand surface height in metres. Outside the domain the edge value continues.
	pub fn height_at(&self, point: Vec2) -> f32 {
		self.bilinear(point, |index| self.texels[index][0])
	}

	pub fn water_depth_at(&self, point: Vec2) -> f32 {
		self.bilinear(point, |index| self.water[index][0])
	}

	fn water_level_at(&self, point: Vec2) -> f32 {
		self.bilinear(point, |index| self.water[index][3])
	}

	fn water_velocity_at(&self, point: Vec2) -> Vec2 {
		Vec2::new(self.bilinear(point, |index| self.water[index][1]), self.bilinear(point, |index| self.water[index][2]))
	}

	/// Depth, current, surface slope and rate of rise at `point`, for the player in the water.
	/// Slope and rise are measured over one and a half cells on either side.
	pub fn water_sample(&self, point: Vec2) -> WaterSample {
		let depth = self.water_depth_at(point);
		if depth < WET {
			return WaterSample { depth, ..WaterSample::default() };
		}
		let reach = 1.5 * self.domain_size / self.resolution as f32;
		let mut slope = Vec2::ZERO;
		let mut divergence = 0.0;
		for axis in [Vec2::X, Vec2::Y] {
			let (ahead, behind) = (point + axis * reach, point - axis * reach);
			let (deep_ahead, deep_behind) = (self.water_depth_at(ahead), self.water_depth_at(behind));
			// Only between wet cells: a dry bank says nothing about the slope of the water.
			let level = |at: Vec2, deep: f32| if deep >= WET { self.water_level_at(at) } else { self.water_level_at(point) };
			let gradient = (level(ahead, deep_ahead) - level(behind, deep_behind)) / (2.0 * reach);
			let flux = |at: Vec2, deep: f32| deep * self.water_velocity_at(at).dot(axis);
			let change = (flux(ahead, deep_ahead) - flux(behind, deep_behind)) / (2.0 * reach);
			slope += axis * gradient;
			divergence += change;
		}
		WaterSample { depth, velocity: self.water_velocity_at(point), slope, rise: -divergence }
	}

	/// Water surface elevation, or `None` where the ground is dry.
	pub fn water_surface_at(&self, point: Vec2) -> Option<f32> {
		let depth = self.water_depth_at(point);
		(depth > 0.01).then(|| self.height_at(point) + depth)
	}
}
