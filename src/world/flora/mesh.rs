//! Geometry of the generated plants: the packed vertex the GPU reads (vertex pulling from binding
//! 180, see shaders/flora/flora_common.glsl) and a builder the generators append parts to.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// Surface kind of a vertex; selects the material in flora_material.glsl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Material {
	Bark = 0,
	Leaf = 1,
	DryLeaf = 2,
	Coconut = 3,
	ShrubLeaf = 4,
	Stem = 5,
	Fibre = 6,
	/// Roots of a palm's root plate where they leave the bole and enter the sand (7 is the grass).
	Root = 8,
	/// Petiole and rachis of a green frond.
	Rachis = 9,
}

/// How a vertex moves in the wind (flora_wind.glsl), all 0..1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wind {
	/// Height share of the stem or trunk the vertex hangs on: the whole plant sways with its square.
	pub sway: f32,
	/// Share of the way along a frond or branch: its tip swings in the gusts.
	pub branch: f32,
	/// Share of the way along a leaflet or leaf: its tip flutters.
	pub flutter: f32,
	/// Phase of the flutter, constant per leaflet.
	pub phase: f32,
}

/// One vertex before packing.
#[derive(Clone, Copy, Debug)]
pub struct VertexInput {
	pub position: Vec3,
	pub normal: Vec3,
	pub material: Material,
	/// Along the part: ring coordinate of a trunk (rings), share along a frond, a stem or a leaf.
	pub param: f32,
	/// Across the part, 0..1: angle round a trunk or stem, side to side over a leaf.
	pub across: f32,
	/// Ambient occlusion baked from the structure, 0..1.
	pub occlusion: f32,
	pub wind: Wind,
	/// Colour multiplier, 0..2 per channel.
	pub tint: Vec3,
	/// Second coordinate of the part, 0..1: height share of a trunk, share along a leaflet.
	pub extra: f32,
}

/// Eight words: position, normal + material, param, across + occlusion, wind, tint + extra.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct FloraVertex {
	pub position: [f32; 3],
	pub normal_material: u32,
	pub param: f32,
	pub across_occlusion: u32,
	pub wind: u32,
	pub tint: u32,
}

fn snorm8(value: f32) -> u32 {
	((value.clamp(-1.0, 1.0) * 127.0).round() as i32 as i8) as u8 as u32
}

fn unorm8(value: f32) -> u32 {
	(value.clamp(0.0, 1.0) * 255.0).round() as u32
}

fn unorm16(value: f32) -> u32 {
	(value.clamp(0.0, 1.0) * 65535.0).round() as u32
}

impl FloraVertex {
	pub fn pack(input: &VertexInput) -> Self {
		let normal = input.normal.normalize_or(Vec3::Y);
		let wind = input.wind;
		Self {
			position: input.position.to_array(),
			normal_material: snorm8(normal.x) | snorm8(normal.y) << 8 | snorm8(normal.z) << 16 | (input.material as u32) << 24,
			param: input.param,
			across_occlusion: unorm16(input.across) | unorm8(input.occlusion) << 16,
			wind: unorm8(wind.sway) | unorm8(wind.branch) << 8 | unorm8(wind.flutter) << 16 | unorm8(wind.phase) << 24,
			tint: unorm8(input.tint.x * 0.5) | unorm8(input.tint.y * 0.5) << 8 | unorm8(input.tint.z * 0.5) << 16 | unorm8(input.extra) << 24,
		}
	}

	pub fn position(&self) -> Vec3 {
		Vec3::from_array(self.position)
	}

	/// The unit normal as packed (snorm8).
	pub fn normal(&self) -> Vec3 {
		let component = |shift: u32| ((self.normal_material >> shift) & 0xff) as u8 as i8 as f32 / 127.0;
		Vec3::new(component(0), component(8), component(16)).normalize_or(Vec3::Y)
	}

	/// The material id (`Material as u8`).
	pub fn material_id(&self) -> u8 {
		(self.normal_material >> 24) as u8
	}

	/// The coordinate across the part, 0..1.
	pub fn across(&self) -> f32 {
		(self.across_occlusion & 0xffff) as f32 / 65535.0
	}
}

/// Vertices and triangles of one level of detail of one plant, indices local to it.
#[derive(Default)]
pub struct MeshBuilder {
	pub vertices: Vec<FloraVertex>,
	pub indices: Vec<u32>,
}

impl MeshBuilder {
	pub fn vertex(&mut self, input: &VertexInput) -> u32 {
		self.vertices.push(FloraVertex::pack(input));
		self.vertices.len() as u32 - 1
	}

	pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
		self.indices.extend_from_slice(&[a, b, c]);
	}

	/// Two triangles a-b-c, c-b-d (a, b one row; c, d the next).
	pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
		self.indices.extend_from_slice(&[a, b, c, c, b, d]);
	}

	/// Strip of `rows` rows of two vertices, starting at `first`, laid out a0 b0 a1 b1 ...
	pub fn ribbon(&mut self, first: u32, rows: u32) {
		for row in 0..rows.saturating_sub(1) {
			let a = first + row * 2;
			self.quad(a, a + 1, a + 2, a + 3);
		}
	}

	/// Tube of `rings` rings of `sides` vertices each (no duplicated seam: the last side wraps).
	pub fn tube(&mut self, first: u32, rings: u32, sides: u32) {
		for ring in 0..rings.saturating_sub(1) {
			for side in 0..sides {
				let next = (side + 1) % sides;
				let a = first + ring * sides + side;
				let b = first + ring * sides + next;
				let c = first + (ring + 1) * sides + side;
				let d = first + (ring + 1) * sides + next;
				self.quad(a, b, c, d);
			}
		}
	}

	/// Tube of `rings` rings of `sides + 1` vertices each: the seam is duplicated, so a coordinate
	/// round the tube can run from 0 to 1 without wrapping inside a triangle.
	pub fn seamed_tube(&mut self, first: u32, rings: u32, sides: u32) {
		let row = sides + 1;
		for ring in 0..rings.saturating_sub(1) {
			for side in 0..sides {
				let a = first + ring * row + side;
				let c = a + row;
				self.quad(a, a + 1, c, c + 1);
			}
		}
	}

	/// Axis-aligned bounds (lower, upper) of every vertex.
	pub fn bounds(&self) -> (Vec3, Vec3) {
		let mut lower = Vec3::splat(f32::MAX);
		let mut upper = Vec3::splat(f32::MIN);
		for vertex in &self.vertices {
			lower = lower.min(vertex.position());
			upper = upper.max(vertex.position());
		}
		if self.vertices.is_empty() {
			return (Vec3::ZERO, Vec3::ZERO);
		}
		(lower, upper)
	}
}
