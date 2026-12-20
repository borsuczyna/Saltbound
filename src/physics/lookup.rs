// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Lookup.ts

//! Immediate answers about sand and water for the hands and the camera. Every question is
//! answered at once from what is known and also sent to the GPU, so whoever asks each frame gets
//! full resolution from the third frame on.

use glam::DVec3;

use super::ground::{sample_point, GroundMap, GroundSample};
use super::probe_port::{ProbeAnswers, ProbeQuestions, POINT_STRIDE, QUERY_STRIDE, RAY_QUERY_STRIDE, RAY_STRIDE};

/// Tag of points that do not belong to a body.
pub const LOOKUP_TAG: i32 = -1;
const MAX_POINTS: usize = 32;
const MAX_RAYS: usize = 4;
/// Two frames of answers are kept, because not everybody asks in every frame.
const KEPT: usize = MAX_POINTS * 2;
/// Answers farther away than this are no better than the coarse map.
const NEAR: f64 = 0.4;
const REACH: f64 = 0.05;
/// Water shallower than this does not stop a ray, the same as in the probe shader.
const FILM: f64 = 0.015;
/// Nothing on the island stands higher than this above the sea, metres.
const HIGHEST: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundKind {
	Sand,
	Water,
}

/// First surface along a ray.
#[derive(Clone, Copy, Debug)]
pub struct GroundHit {
	pub point: DVec3,
	pub kind: GroundKind,
}

#[derive(Clone)]
struct Seen {
	time: f64,
	x: f64,
	z: f64,
	data: [f32; POINT_STRIDE],
}

#[derive(Clone)]
struct SeenRay {
	time: f64,
	query: [f32; RAY_QUERY_STRIDE],
	hit: [f32; RAY_STRIDE],
}

struct Ray {
	origin: DVec3,
	direction: DVec3,
	far: f64,
}

pub struct Lookup {
	pub sea_level: f64,
	domain: f64,
	wanted: Vec<(f64, f64)>,
	seen: Vec<Seen>,
	slot: usize,
	rays: Vec<Ray>,
	seen_rays: Vec<SeenRay>,
	ray_slot: usize,
}

impl Lookup {
	pub fn new(domain: f64) -> Self {
		Self {
			sea_level: 0.0,
			domain,
			wanted: Vec::with_capacity(MAX_POINTS),
			seen: vec![Seen { time: -1e9, x: 0.0, z: 0.0, data: [0.0; POINT_STRIDE] }; KEPT],
			slot: 0,
			rays: Vec::with_capacity(MAX_RAYS),
			seen_rays: vec![SeenRay { time: -1e9, query: [0.0; RAY_QUERY_STRIDE], hit: [0.0; RAY_STRIDE] }; MAX_RAYS * 2],
			ray_slot: 0,
		}
	}

	/// Sends the questions of this frame.
	pub fn ask(&mut self, port: &mut ProbeQuestions) {
		for &(x, z) in &self.wanted {
			port.point(x, z, REACH, LOOKUP_TAG);
		}
		self.wanted.clear();
		for ray in &self.rays {
			port.ray(ray.origin, ray.direction, ray.far, 0);
		}
		self.rays.clear();
	}

	pub fn store(&mut self, a: &ProbeAnswers, first: usize, count: usize) {
		for i in first..first + count {
			let s = &mut self.seen[self.slot];
			self.slot = (self.slot + 1) % KEPT;
			s.time = a.time;
			s.x = a.queries[i * QUERY_STRIDE] as f64;
			s.z = a.queries[i * QUERY_STRIDE + 1] as f64;
			s.data.copy_from_slice(&a.points[i * POINT_STRIDE..(i + 1) * POINT_STRIDE]);
		}
	}

	pub fn store_rays(&mut self, a: &ProbeAnswers) {
		for i in 0..a.rays {
			let slots = self.seen_rays.len();
			let s = &mut self.seen_rays[self.ray_slot];
			self.ray_slot = (self.ray_slot + 1) % slots;
			s.time = a.time;
			s.query.copy_from_slice(&a.ray_queries[i * RAY_QUERY_STRIDE..(i + 1) * RAY_QUERY_STRIDE]);
			s.hit.copy_from_slice(&a.ray_hits[i * RAY_STRIDE..(i + 1) * RAY_STRIDE]);
		}
	}

	/// Sand and water at a point, from the nearest fresh answer, else from the coarse map.
	pub fn sample(&mut self, map: &GroundMap, x: f64, z: f64, time: f64) -> GroundSample {
		self.want(x, z);
		let mut best: Option<&Seen> = None;
		let mut score = NEAR * NEAR;
		for s in &self.seen {
			let age = time - s.time;
			if age > 0.6 {
				continue;
			}
			let (dx, dz) = (x - s.x, z - s.z);
			// A fresher answer may lie a little farther away.
			let d = dx * dx + dz * dz + age * age * 0.2;
			if d < score {
				score = d;
				best = Some(s);
			}
		}
		match best {
			Some(s) => sample_point(&s.data, x - s.x, z - s.z, time - s.time),
			None if x.abs().max(z.abs()) > self.domain / 2.0 => self.open(),
			None => map.sample(x, z),
		}
	}

	/// The sea outside the simulated square.
	fn open(&self) -> GroundSample {
		GroundSample { level: self.sea_level, depth: 8.0, sand: self.sea_level - 8.0, moisture: 1.0, ..GroundSample::default() }
	}

	fn want(&mut self, x: f64, z: f64) {
		if !(x + z).is_finite() || self.wanted.len() >= MAX_POINTS {
			return;
		}
		if self.wanted.iter().any(|&(wx, wz)| (wx - x).abs() + (wz - z).abs() < 0.01) {
			return;
		}
		self.wanted.push((x, z));
	}

	/// First surface along a ray; `direction` must have unit length.
	pub fn ground(&mut self, map: &GroundMap, origin: DVec3, direction: DVec3, far: f64, time: f64) -> Option<GroundHit> {
		if self.rays.len() < MAX_RAYS {
			self.rays.push(Ray { origin, direction, far });
		}
		let mut best: Option<&SeenRay> = None;
		let mut score = 0.35;
		for s in &self.seen_rays {
			if time - s.time > 0.5 {
				continue;
			}
			let q = &s.query;
			let turn = DVec3::new(direction.x - q[4] as f64, direction.y - q[5] as f64, direction.z - q[6] as f64).length();
			let shift = DVec3::new(origin.x - q[0] as f64, origin.y - q[1] as f64, origin.z - q[2] as f64).length();
			let d = turn + 0.5 * shift + (time - s.time) * 0.3;
			if d < score {
				score = d;
				best = Some(s);
			}
		}
		if let Some(best) = best {
			let h = |k: usize| best.hit[k] as f64;
			let still = score - (time - best.time) * 0.3 < 0.004;
			if h(0) == 0.0 {
				if still {
					return None;
				}
			} else {
				let normal = DVec3::new(h(5), h(6), h(7));
				let at = DVec3::new(h(2), h(3), h(4));
				let down = normal.dot(direction);
				let t = normal.dot(at - origin) / if down.abs() > 1e-4 { down } else { 1e-4 };
				let point = origin + direction * t;
				let off = (point - at).length();
				if down.abs() > 0.015 && t > 0.0 && t <= far && off < 0.3f64.max(0.1 * h(1)) {
					let kind = if h(0) > 1.5 { GroundKind::Water } else { GroundKind::Sand };
					return Some(GroundHit { point, kind });
				}
				if still && t > far {
					return None;
				}
			}
		}
		self.march(map, origin, direction, far)
	}

	fn at(&self, map: &GroundMap, o: DVec3, d: DVec3, t: f64) -> GroundSample {
		let (x, z) = (o.x + d.x * t, o.z + d.z * t);
		if x.abs().max(z.abs()) > self.domain / 2.0 {
			self.open()
		} else {
			map.sample(x, z)
		}
	}

	/// Same question on the coarse map, for the first frames after a jump.
	fn march(&self, map: &GroundMap, o: DVec3, d: DVec3, far: f64) -> Option<GroundHit> {
		if !map.known() {
			return None;
		}
		let start = self.at(map, o, d, 0.0);
		let under = start.depth > FILM && o.y < start.level;
		let inside = |g: &GroundSample, y: f64| y < g.sand || (g.depth > FILM && if under { y > g.level } else { y < g.level });
		let mut t0 = 0.0;
		for _ in 0..400 {
			if t0 >= far {
				break;
			}
			let height = o.y + d.y * t0;
			if d.y >= 0.0 && height > HIGHEST {
				return None;
			}
			let t1 = if height > HIGHEST {
				far.min(t0 + 0.2f64.max((height - HIGHEST) / -d.y))
			} else {
				far.min(t0 + 0.2 + 0.01 * t0)
			};
			let g = self.at(map, o, d, t1);
			if inside(&g, o.y + d.y * t1) {
				let (mut a, mut b) = (t0, t1);
				for _ in 0..14 {
					let m = 0.5 * (a + b);
					if inside(&self.at(map, o, d, m), o.y + d.y * m) {
						b = m;
					} else {
						a = m;
					}
				}
				let g = self.at(map, o, d, b);
				let hit_sand = o.y + d.y * b <= g.sand + 0.002 || g.depth <= FILM;
				let kind = if hit_sand { GroundKind::Sand } else { GroundKind::Water };
				return Some(GroundHit { point: o + d * b, kind });
			}
			t0 = t1;
		}
		None
	}
}
