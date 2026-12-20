// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Ground.ts

//! What the CPU knows about sand and water. Both live on the GPU; answers to point queries arrive
//! two or three frames late. Every body keeps the last answers around it and extrapolates with
//! value plus gradient.

use super::math::{clamp, smoothstep};
use super::probe_port::{ProbeAnswers, MAP_STRIDE, POINT_STRIDE, PROBE, QUERY_STRIDE};

pub const RING: usize = 8;
/// Ring plus contact samples per body.
pub const PATCH: usize = 24;

const CLEAR: f64 = 0.0025;

/// The ground at one point, as the controls and the camera see it.
#[derive(Clone, Copy, Debug, Default)]
pub struct GroundSample {
	/// Water surface elevation; equals the sand height where it is dry.
	pub level: f64,
	pub depth: f64,
	pub flow_x: f64,
	pub flow_z: f64,
	pub sand: f64,
	pub slope_x: f64,
	pub slope_z: f64,
	pub moisture: f64,
	pub foam: f64,
	pub breaking: f64,
}

/// The surroundings of one body.
#[derive(Clone)]
pub struct GroundPatch {
	pub count: usize,
	/// World time of the state that is stored here, -1 before the first answer.
	pub time: f64,
	x: [f64; PATCH],
	z: [f64; PATCH],
	sand: [f64; PATCH],
	sx: [f64; PATCH],
	sz: [f64; PATCH],
	depth: [f64; PATCH],
	level: [f64; PATCH],
	rise: [f64; PATCH],
	u: [f64; PATCH],
	w: [f64; PATCH],
	/// 1 where the sample sees open ground, 0 under another solid.
	open: [f64; PATCH],
	rest: [f64; RING],

	/// Centre of the ring.
	pub cx: f64,
	pub cz: f64,
	/// Undisturbed sand around the body: height at the centre and gradient.
	pub base: f64,
	pub base_x: f64,
	pub base_z: f64,
	/// Highest sand in reach.
	pub top: f64,
	pub moisture: f64,
	pub looseness: f64,
	/// Share of the surroundings that is under water, 0..1.
	pub wet: f64,
	/// Water plane at the centre, its gradient and how fast it rises.
	pub water: f64,
	pub water_x: f64,
	pub water_z: f64,
	pub water_rise: f64,
	/// Greatest depth around the body.
	pub deep: f64,
	pub flow_x: f64,
	pub flow_z: f64,
	pub breaking: f64,
	pub foam: f64,

	/// Gradient of the last `at`.
	pub gx: f64,
	pub gz: f64,
	/// Stored answers that `derive` has not looked at yet.
	pub stale: bool,
}

impl Default for GroundPatch {
	fn default() -> Self {
		Self {
			count: 0,
			time: -1.0,
			x: [0.0; PATCH],
			z: [0.0; PATCH],
			sand: [0.0; PATCH],
			sx: [0.0; PATCH],
			sz: [0.0; PATCH],
			depth: [0.0; PATCH],
			level: [0.0; PATCH],
			rise: [0.0; PATCH],
			u: [0.0; PATCH],
			w: [0.0; PATCH],
			open: [0.0; PATCH],
			rest: [0.0; RING],
			cx: 0.0,
			cz: 0.0,
			base: 0.0,
			base_x: 0.0,
			base_z: 0.0,
			top: -1e3,
			moisture: 0.0,
			looseness: 0.0,
			wet: 0.0,
			water: -1e3,
			water_x: 0.0,
			water_z: 0.0,
			water_rise: 0.0,
			deep: 0.0,
			flow_x: 0.0,
			flow_z: 0.0,
			breaking: 0.0,
			foam: 0.0,
			gx: 0.0,
			gz: 0.0,
			stale: false,
		}
	}
}

impl GroundPatch {
	pub fn known(&self) -> bool {
		self.time >= 0.0
	}

	/// Stores `count` consecutive answers: the first RING ones surround the body, the rest lie below
	/// it. The caller runs `derive` itself, once for several frames of answers that arrive together.
	pub fn store(&mut self, answers: &ProbeAnswers, first: usize, count: usize) {
		let n = count.min(PATCH);
		let (mut moisture, mut looseness, mut breaking, mut foam) = (0.0, 0.0, 0.0f64, 0.0);
		self.top = -1e3;
		self.deep = 0.0;
		for k in 0..n {
			let q = (first + k) * QUERY_STRIDE;
			let p = (first + k) * POINT_STRIDE;
			let d = &answers.points;
			let value = |index: usize| d[p + index] as f64;
			self.x[k] = answers.queries[q] as f64;
			self.z[k] = answers.queries[q + 1] as f64;
			let sand = value(PROBE.sand);
			self.sand[k] = sand;
			self.sx[k] = clamp(value(PROBE.slope_x), -1.6, 1.6);
			self.sz[k] = clamp(value(PROBE.slope_z), -1.6, 1.6);
			self.depth[k] = value(PROBE.depth).max(0.0);
			self.level[k] = value(PROBE.level);
			self.rise[k] = clamp(value(PROBE.rise), -2.0, 2.0);
			self.u[k] = value(PROBE.flow_x);
			self.w[k] = value(PROBE.flow_z);
			let covered = value(PROBE.solid_top) > sand + 0.012 && value(PROBE.solid_bottom) < sand + 0.02;
			self.open[k] = if k < RING && covered { 0.0 } else { 1.0 };
			self.top = self.top.max(sand);
			if k < RING {
				moisture += value(PROBE.moisture);
				looseness += value(PROBE.looseness);
				breaking = breaking.max(value(PROBE.breaking));
				foam += value(PROBE.foam);
			}
		}
		self.count = n;
		self.time = answers.time;
		self.moisture = moisture / RING as f64;
		self.looseness = looseness / RING as f64;
		self.breaking = breaking;
		self.foam = foam / RING as f64;
		self.stale = true;
	}

	/// Fills the patch from the coarse map, for bodies that appear out of nowhere.
	pub fn guess(&mut self, map: &GroundMap, x: f64, z: f64, radius: f64, time: f64) {
		let g = map.sample(x, z);
		for k in 0..RING {
			let a = (k as f64 / RING as f64) * std::f64::consts::TAU;
			self.x[k] = x + a.cos() * radius;
			self.z[k] = z + a.sin() * radius;
			self.sand[k] = g.sand + g.slope_x * a.cos() * radius + g.slope_z * a.sin() * radius;
			self.sx[k] = g.slope_x;
			self.sz[k] = g.slope_z;
			self.depth[k] = g.depth;
			self.level[k] = g.level;
			self.rise[k] = 0.0;
			self.u[k] = g.flow_x;
			self.w[k] = g.flow_z;
			self.open[k] = 1.0;
		}
		self.count = RING;
		self.time = time;
		self.top = g.sand + g.slope_x.hypot(g.slope_z) * radius;
		self.moisture = g.moisture;
		self.looseness = 0.0;
		self.breaking = g.breaking;
		self.foam = g.foam;
		self.derive();
	}

	/// Centre, undisturbed sand, water plane and current from the stored answers.
	pub fn derive(&mut self) {
		self.stale = false;
		let (mut cx, mut cz) = (0.0, 0.0);
		for k in 0..RING {
			cx += self.x[k];
			cz += self.z[k];
		}
		cx /= RING as f64;
		cz /= RING as f64;
		self.cx = cx;
		self.cz = cz;

		let plane = fit_plane(&self.x, &self.z, &self.sand, &self.open, cx, cz, 1.2);
		self.base = plane[0];
		self.base_x = plane[1];
		self.base_z = plane[2];
		for k in 0..RING {
			self.rest[k] = self.sand[k] - (plane[0] + plane[1] * (self.x[k] - cx) + plane[2] * (self.z[k] - cz));
		}

		let mut weight = [0.0; PATCH];
		let (mut wet, mut rise, mut fx, mut fz, mut fw, mut deep) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0f64);
		for k in 0..RING {
			let w = smoothstep(0.0015, 0.008, self.depth[k]) * (0.15 + 0.85 * self.open[k]);
			weight[k] = w;
			wet += w;
			rise += w * self.rise[k];
			let f = w * (0.2 + self.u[k].hypot(self.w[k]));
			fx += f * self.u[k];
			fz += f * self.w[k];
			fw += f;
			deep = deep.max(self.depth[k]);
		}
		self.wet = wet / RING as f64;
		self.deep = deep;
		if wet > 0.02 {
			let plane = fit_plane(&self.x, &self.z, &self.level, &weight, cx, cz, 0.6);
			self.water = plane[0];
			self.water_x = plane[1];
			self.water_z = plane[2];
			self.water_rise = rise / wet;
			self.flow_x = fx / fw;
			self.flow_z = fz / fw;
		} else {
			self.water = -1e3;
			self.water_x = 0.0;
			self.water_z = 0.0;
			self.water_rise = 0.0;
			self.flow_x = 0.0;
			self.flow_z = 0.0;
		}
	}

	/// Sand height below a point, with its gradient in `gx` and `gz`.
	pub fn at(&mut self, x: f64, z: f64) -> f64 {
		let (mut sw, mut sh, mut gx, mut gz) = (0.0, 0.0, 0.0, 0.0);
		for k in 0..self.count {
			let dx = x - self.x[k];
			let dz = z - self.z[k];
			let d = dx * dx + dz * dz + 6e-5;
			let w = 1.0 / (d * d);
			sw += w;
			sh += w * (self.sand[k] + self.sx[k] * dx + self.sz[k] * dz);
			gx += w * self.sx[k];
			gz += w * self.sz[k];
		}
		let n = 1.0 / sw;
		self.gx = gx * n;
		self.gz = gz * n;
		sh * n
	}

	/// Height the sand would have here without the body: continues the surroundings inwards.
	pub fn free(&self, x: f64, z: f64) -> f64 {
		let (mut sw, mut sr) = (1e-6, 0.0);
		for k in 0..RING {
			let dx = x - self.x[k];
			let dz = z - self.z[k];
			let d = dx * dx + dz * dz + CLEAR;
			let w = self.open[k] / (d * d);
			sw += w;
			sr += w * self.rest[k];
		}
		self.base + self.base_x * (x - self.cx) + self.base_z * (z - self.cz) + sr / sw
	}

	/// Water surface above a point, carried forward to `time`.
	pub fn surface(&self, x: f64, z: f64, time: f64) -> f64 {
		self.water + self.water_x * (x - self.cx) + self.water_z * (z - self.cz) + self.water_rise * clamp(time - self.time, 0.0, 0.12)
	}
}

/// Weighted least squares plane through the ring: value at (cx, cz) and gradient limited to `steep`.
fn fit_plane(x: &[f64], z: &[f64], y: &[f64], w: &[f64], cx: f64, cz: f64, steep: f64) -> [f64; 3] {
	let (mut s, mut sx, mut sz, mut sy) = (1e-9, 0.0, 0.0, 0.0);
	for k in 0..RING {
		s += w[k];
		sx += w[k] * (x[k] - cx);
		sz += w[k] * (z[k] - cz);
		sy += w[k] * y[k];
	}
	if s < 1e-3 {
		// Everything is covered: the lowest sample is the best guess.
		let low = y[..RING].iter().copied().fold(f64::INFINITY, f64::min);
		return [low, 0.0, 0.0];
	}
	let (mx, mz, my) = (sx / s, sz / s, sy / s);
	let (mut xx, mut zz, mut xz, mut xy, mut zy) = (1e-9, 1e-9, 0.0, 0.0, 0.0);
	for k in 0..RING {
		let dx = x[k] - cx - mx;
		let dz = z[k] - cz - mz;
		let dy = y[k] - my;
		xx += w[k] * dx * dx;
		zz += w[k] * dz * dz;
		xz += w[k] * dx * dz;
		xy += w[k] * dx * dy;
		zy += w[k] * dz * dy;
	}
	// A little regularisation: samples on one line say nothing about the direction across.
	let r = 0.02 * (xx + zz);
	xx += r;
	zz += r;
	let det = xx * zz - xz * xz;
	let mut a = (xy * zz - zy * xz) / det;
	let mut b = (zy * xx - xy * xz) / det;
	let g = a.hypot(b);
	if g > steep {
		a *= steep / g;
		b *= steep / g;
	}
	[my - a * mx - b * mz, a, b]
}

/// The whole domain at half a metre, refreshed a few rows per frame. Answers questions about
/// places nobody asked for before.
#[derive(Default)]
pub struct GroundMap {
	data: Vec<f32>,
	size: usize,
	rows: usize,
	seen: Vec<bool>,
	domain: f64,
}

impl GroundMap {
	pub fn new(domain: f64) -> Self {
		Self { domain, ..Default::default() }
	}

	pub fn known(&self) -> bool {
		self.size > 0 && self.rows == self.size
	}

	pub fn store(&mut self, answers: &ProbeAnswers) {
		if answers.map_size == 0 {
			return;
		}
		if answers.map_size != self.size {
			self.size = answers.map_size;
			self.data = vec![0.0; self.size * self.size * MAP_STRIDE];
			self.seen = vec![false; self.size];
			self.rows = 0;
		}
		let width = self.size * MAP_STRIDE;
		let mut row = answers.map_first;
		let mut offset = 0;
		while row < self.size {
			self.data[row * width..(row + 1) * width].copy_from_slice(&answers.map[offset..offset + width]);
			if !self.seen[row] {
				self.seen[row] = true;
				self.rows += 1;
			}
			row += answers.map_step;
			offset += width;
		}
	}

	/// Bilinear. Cells: level, depth, sand, moisture, flow x, flow z, foam, breaking.
	pub fn sample(&self, x: f64, z: f64) -> GroundSample {
		let mut out = GroundSample::default();
		let n = self.size;
		if n == 0 {
			return out;
		}
		let fx = clamp((x / self.domain + 0.5) * n as f64 - 0.5, 0.0, n as f64 - 1.001);
		let fz = clamp((z / self.domain + 0.5) * n as f64 - 0.5, 0.0, n as f64 - 1.001);
		let (i, j) = (fx.floor() as usize, fz.floor() as usize);
		let (u, v) = (fx - i as f64, fz - j as f64);
		let a = (j * n + i) * MAP_STRIDE;
		let b = a + MAP_STRIDE;
		let c = a + n * MAP_STRIDE;
		let d = c + MAP_STRIDE;
		let data = |index: usize| self.data[index] as f64;
		let at = |k: usize| (data(a + k) * (1.0 - u) + data(b + k) * u) * (1.0 - v) + (data(c + k) * (1.0 - u) + data(d + k) * u) * v;
		let cell = self.domain / n as f64;
		out.sand = at(2);
		out.slope_x = ((data(b + 2) - data(a + 2)) * (1.0 - v) + (data(d + 2) - data(c + 2)) * v) / cell;
		out.slope_z = ((data(c + 2) - data(a + 2)) * (1.0 - u) + (data(d + 2) - data(b + 2)) * u) / cell;
		// The level only means something where there is water.
		let (mut wet, mut level) = (0.0, 0.0);
		for (corner, weight) in [(a, (1.0 - u) * (1.0 - v)), (b, u * (1.0 - v)), (c, (1.0 - u) * v), (d, u * v)] {
			if data(corner + 1) > 0.002 {
				wet += weight;
				level += weight * data(corner);
			}
		}
		if wet > 0.001 {
			level /= wet;
		}
		out.depth = if wet > 0.001 { (level - out.sand).max(0.0) } else { 0.0 };
		out.level = if out.depth > 0.0 { level } else { out.sand };
		out.moisture = at(3);
		out.flow_x = if out.depth > 0.0 { at(4) } else { 0.0 };
		out.flow_z = if out.depth > 0.0 { at(5) } else { 0.0 };
		out.foam = at(6);
		out.breaking = at(7);
		out
	}
}

/// Probe answer of one point, read as a ground sample at an offset (used by `Lookup`).
pub fn sample_point(point: &[f32], dx: f64, dz: f64, age: f64) -> GroundSample {
	let value = |index: usize| point[index] as f64;
	let mut out = GroundSample { slope_x: value(PROBE.slope_x), slope_z: value(PROBE.slope_z), ..Default::default() };
	out.sand = value(PROBE.sand) + out.slope_x * dx + out.slope_z * dz;
	let wet = value(PROBE.depth) > 0.0012;
	let level = value(PROBE.level)
		+ value(PROBE.level_slope_x) * dx
		+ value(PROBE.level_slope_z) * dz
		+ value(PROBE.rise) * clamp(age, 0.0, 0.1);
	out.depth = if wet { (level - out.sand).max(0.0) } else { 0.0 };
	out.level = if out.depth > 0.0 { level } else { out.sand };
	out.flow_x = if out.depth > 0.0 { value(PROBE.flow_x) } else { 0.0 };
	out.flow_z = if out.depth > 0.0 { value(PROBE.flow_z) } else { 0.0 };
	out.moisture = value(PROBE.moisture);
	out.foam = value(PROBE.foam);
	out.breaking = value(PROBE.breaking);
	out
}
