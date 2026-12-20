//! Building blocks of the procedural litter meshes: a seeded random source and parametric
//! surfaces turned into triangle lists with smooth normals. Meshes are drawn by vertex pulling
//! (`shaders/litter/litter.vert`), so they are plain triangle lists without indices.
//!
//! Local frame of every item: x along its length, y up from the ground it lies on, z across.

use glam::{Vec2, Vec3};

/// One vertex as the shaders read it: two vec4 (position + u, normal + v).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LitterVertex {
	pub position: Vec3,
	pub normal: Vec3,
	/// u along the item (0 base .. 1 tip), v across it (0 .. 1).
	pub uv: Vec2,
}

impl LitterVertex {
	pub fn packed(&self) -> [f32; 8] {
		let p = self.position;
		let n = self.normal;
		[p.x, p.y, p.z, self.uv.x, n.x, n.y, n.z, self.uv.y]
	}
}

/// Small deterministic random source (PCG32), so a seed always grows the same mesh.
pub struct Seeded {
	state: u64,
}

impl Seeded {
	pub fn new(seed: u64) -> Self {
		let mut random = Self { state: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x2545_f491_4f6c_dd1d };
		random.next();
		random
	}

	pub fn next(&mut self) -> u32 {
		let old = self.state;
		self.state = old.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
		let shifted = (((old >> 18) ^ old) >> 27) as u32;
		shifted.rotate_right((old >> 59) as u32)
	}

	/// Uniform in [0, 1).
	pub fn unit(&mut self) -> f32 {
		(self.next() >> 8) as f32 / 16_777_216.0
	}

	/// Uniform in [low, high).
	pub fn range(&mut self, low: f32, high: f32) -> f32 {
		low + (high - low) * self.unit()
	}

	/// Uniform in [-1, 1).
	pub fn signed(&mut self) -> f32 {
		self.unit() * 2.0 - 1.0
	}
}

/// Collects the triangles of one mesh.
#[derive(Default)]
pub struct MeshBuilder {
	pub vertices: Vec<LitterVertex>,
}

impl MeshBuilder {
	/// A grid over the parameters (u, v) in [0, 1]^2 with `columns` x `rows` quads. Normals follow
	/// d/du x d/dv; `wrap_v` closes the surface around v (tubes, shells of revolution).
	pub fn surface(&mut self, columns: usize, rows: usize, wrap_v: bool, shape: impl Fn(f32, f32) -> Vec3) {
		let point = |i: usize, j: usize| {
			let u = i as f32 / columns as f32;
			let v = if wrap_v { (j % rows) as f32 / rows as f32 } else { j as f32 / rows as f32 };
			(u, v)
		};
		let normal = |u: f32, v: f32| {
			let e = 1.0e-3;
			let du = shape((u + e).min(1.0), v) - shape((u - e).max(0.0), v);
			let dv = if wrap_v {
				shape(u, (v + e).rem_euclid(1.0)) - shape(u, (v - e).rem_euclid(1.0))
			} else {
				shape(u, (v + e).min(1.0)) - shape(u, (v - e).max(0.0))
			};
			du.cross(dv).try_normalize().unwrap_or(Vec3::Y)
		};
		let vertex = |i: usize, j: usize| {
			let (u, v) = point(i, j);
			LitterVertex { position: shape(u, v), normal: normal(u, v), uv: Vec2::new(u, j as f32 / rows as f32) }
		};
		for i in 0..columns {
			for j in 0..rows {
				let a = vertex(i, j);
				let b = vertex(i + 1, j);
				let c = vertex(i + 1, j + 1);
				let d = vertex(i, j + 1);
				self.vertices.extend_from_slice(&[a, b, c, a, c, d]);
			}
		}
	}

	/// A flat-shaded quad a-b-c-d, wound so that its face looks along `outward`.
	pub fn quad(&mut self, corners: [Vec3; 4], outward: Vec3, uv: Vec2) {
		let [a, b, c, d] = corners;
		let mut normal = (b - a).cross(c - a).try_normalize().unwrap_or(outward);
		let order = if normal.dot(outward) < 0.0 {
			normal = -normal;
			[a, c, b, a, d, c]
		} else {
			[a, b, c, a, c, d]
		};
		for position in order {
			self.vertices.push(LitterVertex { position, normal, uv });
		}
	}

	/// A thick curved plate: the mid surface `mid(u, v)` with its unit normal `up(u, v)`, grown by
	/// half the thickness to both sides and closed along its four edges.
	pub fn slab(&mut self, columns: usize, rows: usize, thickness: f32, mid: impl Fn(f32, f32) -> Vec3, up: impl Fn(f32, f32) -> Vec3) {
		let top = |u: f32, v: f32| mid(u, v) + up(u, v) * (0.5 * thickness);
		let bottom = |u: f32, v: f32| mid(u, v) - up(u, v) * (0.5 * thickness);
		let centre = mid(0.5, 0.5);
		for i in 0..columns {
			for j in 0..rows {
				let (u0, u1) = (i as f32 / columns as f32, (i + 1) as f32 / columns as f32);
				let (v0, v1) = (j as f32 / rows as f32, (j + 1) as f32 / rows as f32);
				let um = 0.5 * (u0 + u1);
				let vm = 0.5 * (v0 + v1);
				let n = up(um, vm);
				let uv = Vec2::new(um, vm);
				self.quad([top(u0, v0), top(u1, v0), top(u1, v1), top(u0, v1)], n, uv);
				self.quad([bottom(u0, v0), bottom(u1, v0), bottom(u1, v1), bottom(u0, v1)], -n, uv);
			}
		}
		let mut rim = |a: (f32, f32), b: (f32, f32)| {
			let outward = (mid(0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1)) - centre).normalize_or_zero();
			let corners = [top(a.0, a.1), top(b.0, b.1), bottom(b.0, b.1), bottom(a.0, a.1)];
			self.quad(corners, outward, Vec2::new(a.0, a.1));
		};
		for i in 0..columns {
			let (u0, u1) = (i as f32 / columns as f32, (i + 1) as f32 / columns as f32);
			rim((u0, 0.0), (u1, 0.0));
			rim((u0, 1.0), (u1, 1.0));
		}
		for j in 0..rows {
			let (v0, v1) = (j as f32 / rows as f32, (j + 1) as f32 / rows as f32);
			rim((0.0, v0), (0.0, v1));
			rim((1.0, v0), (1.0, v1));
		}
	}

	/// Appends another mesh.
	pub fn append(&mut self, other: MeshBuilder) {
		self.vertices.extend(other.vertices);
	}

	/// Moves the mesh so that its outline is centred on the origin in x and z; returns the shift.
	pub fn centre_xz(&mut self) -> Vec3 {
		let (mut low, mut high) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
		for vertex in &self.vertices {
			let p = Vec2::new(vertex.position.x, vertex.position.z);
			low = low.min(p);
			high = high.max(p);
		}
		let centre = 0.5 * (low + high);
		for vertex in &mut self.vertices {
			vertex.position.x -= centre.x;
			vertex.position.z -= centre.y;
		}
		Vec3::new(-centre.x, 0.0, -centre.y)
	}

	/// Extent of the mesh around its origin: x half the length, y the height, z half the width.
	pub fn bounds(&self) -> Vec3 {
		self.vertices.iter().fold(Vec3::ZERO, |bounds, vertex| {
			let p = vertex.position;
			Vec3::new(bounds.x.max(p.x.abs()), bounds.y.max(p.y), bounds.z.max(p.z.abs()))
		})
	}

	/// Lowest point of the mesh.
	pub fn lowest(&self) -> f32 {
		self.vertices.iter().map(|v| v.position.y).fold(f32::INFINITY, f32::min)
	}

	/// Moves the mesh so that its lowest point touches y = `ground`; returns the shift.
	pub fn rest_on(&mut self, ground: f32) -> Vec3 {
		let lift = ground - self.lowest();
		for vertex in &mut self.vertices {
			vertex.position.y += lift;
		}
		Vec3::Y * lift
	}
}

/// Ribbon of a leaflet or blade along x from 0 to `length`: width(t) across, its two halves folded
/// up by `fold` along the midrib, the whole arched by `arch` and turned by `twist` (rad) along it.
pub struct Ribbon {
	pub length: f32,
	pub width: f32,
	pub fold: f32,
	pub arch: f32,
	pub twist: f32,
	/// Sideways bow of the midrib (m at the middle).
	pub bow: f32,
}

impl Ribbon {
	/// Point at t along (0..1) and s across (0..1), lying at the origin along +x; d/dt x d/ds points up.
	pub fn point(&self, t: f32, s: f32, taper: impl Fn(f32) -> f32) -> Vec3 {
		let half = 0.5 * self.width * taper(t);
		let across = (1.0 - 2.0 * s) * half;
		let lift = self.fold * across.abs() + self.arch * (2.0 * t - 1.0).powi(2);
		let angle = self.twist * t;
		let (sin, cos) = angle.sin_cos();
		let side = self.bow * 4.0 * t * (1.0 - t);
		Vec3::new(t * self.length, lift * cos + across * sin, side + across * cos - lift * sin * 0.3)
	}
}
