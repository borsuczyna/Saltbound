//! The stem of a coconut palm: a leaning, upward-curving axis (the trunk leans out at its foot and
//! turns back towards the light as it grows), a swollen bole at the base, a slender shaft that
//! tapers towards the crown, and the leaf-scar rings as a ring coordinate along it that the bark
//! shader turns into grooves. Local frame: foot at the origin, leaning towards +X.

use glam::{Vec2, Vec3};

use super::mesh::{Material, MeshBuilder, VertexInput, Wind};
use super::random::FloraRng;

/// Shape of one trunk, metres and radians.
#[derive(Clone, Copy, Debug)]
pub struct TrunkParams {
	pub height: f32,
	/// Radius of the shaft just above the bole, and under the crown.
	pub base_radius: f32,
	pub top_radius: f32,
	/// Extra radius of the swollen foot (bole) and the height over which it fades.
	pub flare: f32,
	pub flare_height: f32,
	/// Angle off the vertical at the foot, towards +X.
	pub lean: f32,
	/// Share of the lean the trunk recovers towards the top (0 straight lean, 1 upright crown).
	pub recovery: f32,
	/// Sideways meander of the axis, metres.
	pub wobble: f32,
	/// Ring spacing near the foot and under the crown, metres.
	pub ring_spacing: [f32; 2],
	/// Length of the fibrous leaf-base collar under the crown.
	pub collar: f32,
}

/// The axis sampled at even arc length steps.
#[derive(Clone, Debug)]
pub struct TrunkAxis {
	pub points: Vec<Vec3>,
	pub tangents: Vec<Vec3>,
	pub radii: Vec<f32>,
	/// Arc length of every point, metres.
	pub lengths: Vec<f32>,
	/// Leaf-scar ring coordinate of every point (one per ring).
	pub rings: Vec<f32>,
}

const AXIS_STEP: f32 = 0.1;

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

impl TrunkParams {
	/// Radius at arc length `s`.
	pub fn radius_at(&self, s: f32) -> f32 {
		let share = (s / self.height).clamp(0.0, 1.0);
		let shaft = self.base_radius + (self.top_radius - self.base_radius) * share.powf(0.8);
		// A gentle mid swelling, as on old coconut trunks.
		let swell = 0.06 * self.base_radius * (std::f32::consts::PI * share).sin();
		let bole = self.flare * (-s / self.flare_height.max(0.05)).exp();
		shaft + swell + bole
	}

	/// Angle off the vertical at arc length `s`: the lean at the foot, recovered over the height.
	fn angle_at(&self, s: f32) -> f32 {
		let share = (s / self.height).clamp(0.0, 1.0);
		self.lean * (1.0 - self.recovery * smoothstep(0.05, 1.0, share).powf(0.8))
	}

	/// The axis from the foot to the base of the crown; `rng` shapes the meander.
	pub fn axis(&self, rng: &mut FloraRng) -> TrunkAxis {
		let steps = (self.height / AXIS_STEP).ceil().max(2.0) as usize;
		let step = self.height / steps as f32;
		let phase = Vec2::new(rng.range(0.0, 6.283), rng.range(0.0, 6.283));
		let wavelength = rng.range(3.5, 6.0);
		let mut point = Vec3::ZERO;
		let mut ring = 0.0;
		let mut axis = TrunkAxis { points: Vec::new(), tangents: Vec::new(), radii: Vec::new(), lengths: Vec::new(), rings: Vec::new() };
		for index in 0..=steps {
			let s = index as f32 * step;
			let angle = self.angle_at(s);
			let meander = self.wobble / self.height.max(1.0)
				* Vec2::new((s / wavelength * 6.283 + phase.x).sin(), (s / wavelength * 4.1 + phase.y).sin());
			let tangent = Vec3::new(angle.sin() + meander.x, angle.cos(), meander.y).normalize();
			axis.points.push(point);
			axis.tangents.push(tangent);
			axis.radii.push(self.radius_at(s));
			axis.lengths.push(s);
			axis.rings.push(ring);
			let share = s / self.height;
			let spacing = self.ring_spacing[0] + (self.ring_spacing[1] - self.ring_spacing[0]) * share.powf(1.4);
			ring += step / spacing.max(0.02);
			point += tangent * step;
		}
		axis
	}
}

impl TrunkAxis {
	pub fn top(&self) -> Vec3 {
		*self.points.last().unwrap()
	}

	pub fn top_tangent(&self) -> Vec3 {
		*self.tangents.last().unwrap()
	}

	/// Point and radius at arc length `s` (clamped).
	pub fn at(&self, s: f32) -> (Vec3, f32) {
		let length = *self.lengths.last().unwrap();
		let position = (s.clamp(0.0, length) / length) * (self.points.len() - 1) as f32;
		let index = (position.floor() as usize).min(self.points.len() - 2);
		let blend = position - index as f32;
		let point = self.points[index].lerp(self.points[index + 1], blend);
		let radius = self.radii[index] + (self.radii[index + 1] - self.radii[index]) * blend;
		(point, radius)
	}

	pub fn length(&self) -> f32 {
		*self.lengths.last().unwrap()
	}
}

/// Detail of a trunk mesh.
#[derive(Clone, Copy, Debug)]
pub struct TrunkDetail {
	pub sides: u32,
	/// Rings per metre of axis (the bole gets denser rings regardless).
	pub rings_per_metre: f32,
}

/// Appends the trunk surface: a tube along the axis with a closed top under the collar.
pub fn build_trunk(mesh: &mut MeshBuilder, params: &TrunkParams, axis: &TrunkAxis, detail: TrunkDetail, tint: Vec3) {
	let length = axis.length();
	let mut stations: Vec<f32> = Vec::new();
	let mut s = 0.0;
	while s < length {
		stations.push(s);
		// Denser near the foot, where the bole curves.
		let near_foot = 1.0 + 3.0 * (-s / params.flare_height.max(0.1)).exp();
		s += 1.0 / (detail.rings_per_metre * near_foot);
	}
	stations.push(length);

	let first = mesh.vertices.len() as u32;
	let mut reference = Vec3::Z;
	for &station in &stations {
		let (point, radius) = axis.at(station);
		let share = station / length;
		let index = ((share * (axis.points.len() - 1) as f32).round() as usize).min(axis.points.len() - 1);
		let tangent = axis.tangents[index];
		let ring = axis.rings[index];
		// Parallel transport of the frame keeps the seam from twisting.
		let side = (reference - tangent * reference.dot(tangent)).normalize_or(Vec3::Z);
		let binormal = tangent.cross(side);
		reference = side;
		let slope = (params.radius_at(station + 0.05) - params.radius_at((station - 0.05).max(0.0))) / 0.1;
		let collar = station > length - params.collar;
		let material = if collar { Material::Fibre } else { Material::Bark };
		for side_index in 0..detail.sides {
			let angle = side_index as f32 / detail.sides as f32 * std::f32::consts::TAU;
			let radial = side * angle.cos() + binormal * angle.sin();
			let normal = (radial - tangent * slope).normalize();
			let foot_shade = 0.55 + 0.45 * smoothstep(0.0, 0.6, station);
			mesh.vertex(&VertexInput {
				position: point + radial * radius,
				normal,
				material,
				param: ring,
				across: side_index as f32 / detail.sides as f32,
				occlusion: foot_shade,
				wind: Wind { sway: share, branch: 0.0, flutter: 0.0, phase: 0.0 },
				tint,
			});
		}
	}
	mesh.tube(first, stations.len() as u32, detail.sides);

	// Cap under the crown, hidden by the leaf bases but closing the silhouette from below.
	let top = axis.top();
	let centre = mesh.vertex(&VertexInput {
		position: top + axis.top_tangent() * 0.05,
		normal: axis.top_tangent(),
		material: Material::Fibre,
		param: *axis.rings.last().unwrap(),
		across: 0.0,
		occlusion: 0.6,
		wind: Wind { sway: 1.0, ..Wind::default() },
		tint,
	});
	let last_ring = first + (stations.len() as u32 - 1) * detail.sides;
	for side_index in 0..detail.sides {
		let next = (side_index + 1) % detail.sides;
		mesh.triangle(last_ring + side_index, last_ring + next, centre);
	}
}
