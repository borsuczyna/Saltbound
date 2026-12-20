//! The stem of a coconut palm: a leaning axis that curves back towards the light (a C, sometimes
//! an S), with an irregular meander; a swollen, lobed bole that sinks into the sand; a slender
//! shaft that tapers towards the crown with a gentle swelling at mid height; the crown shaft
//! thickened by the leaf bases. The leaf-scar rings are a ring coordinate along it, unevenly
//! spaced (closer towards the crown), tilted and wavy round the trunk; near the foot they are
//! modelled in the surface (a lip above every scar), higher up the bark shader draws them.
//! Local frame: foot at the origin, leaning towards +X.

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
	/// Signed S bend: the upper trunk swings back and forth by about this angle, radians.
	pub bend: f32,
	/// Sideways meander of the axis, metres.
	pub wobble: f32,
	/// Ring spacing near the foot and under the crown, metres.
	pub ring_spacing: [f32; 2],
	/// Length of the fibrous leaf-base collar under the crown.
	pub collar: f32,
	/// Relief of the leaf-scar rings (lip over groove), metres.
	pub scar_depth: f32,
	/// Thickening of the crown shaft by the leaf bases, share of the top radius.
	pub crown_swell: f32,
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

/// Seeded irregularities of one trunk surface: lobes of the bole, tilt and waviness of the rings.
#[derive(Clone, Copy, Debug)]
pub struct TrunkSurface {
	lobe_phase: [f32; 3],
	tilt_phase: f32,
	tilt_drift: f32,
	wave_phase: f32,
	strength_seed: u32,
}

/// Detail of a trunk mesh.
#[derive(Clone, Copy, Debug)]
pub struct TrunkDetail {
	pub sides: u32,
	/// Rings of vertices per metre of axis, at least.
	pub rings_per_metre: f32,
	/// Vertex rings per leaf-scar ring near the foot, where the scars are modelled (0: never).
	pub relief_rings: f32,
	/// Height up to which the scars are modelled at full detail, metres.
	pub relief_height: f32,
}

const AXIS_STEP: f32 = 0.1;
/// The trunk goes on into the sand below its foot, metres.
const BURIED: f32 = 0.4;

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

fn hash_unit(value: u32) -> f32 {
	super::random::hash_unit(value)
}

/// Relief of one ring interval, 0 at the scar (f = 0 and 1), a lip just above it that fades
/// towards the next scar: every internode sits on the one below with a small step.
pub fn scar_profile(f: f32) -> f32 {
	smoothstep(0.0, 0.14, f) * (1.0 - f).powf(1.2) - 0.4
}

impl TrunkParams {
	/// Radius of the round shaft at arc length `s` (no lobes, no rings).
	pub fn radius_at(&self, s: f32) -> f32 {
		let share = (s / self.height).clamp(0.0, 1.0);
		let shaft = self.base_radius + (self.top_radius - self.base_radius) * share.powf(0.8);
		// A gentle mid swelling, as on old coconut trunks.
		let swell = 0.07 * self.base_radius * (std::f32::consts::PI * share).sin().powi(2);
		let bole = self.flare * (-s.max(0.0) / self.flare_height.max(0.05)).exp();
		let below = 1.0 + 0.25 * (-s).max(0.0);
		let shaft_top = smoothstep(self.height - self.collar * 1.8, self.height - 0.1, s);
		(shaft + swell + bole) * below * (1.0 + self.crown_swell * shaft_top)
	}

	/// Angle off the vertical at arc length `s`: the lean at the foot, recovered over the height,
	/// with the S bend on top.
	fn angle_at(&self, s: f32) -> f32 {
		let share = (s / self.height).clamp(0.0, 1.0);
		let recovered = self.lean * (1.0 - self.recovery * smoothstep(0.05, 1.0, share).powf(0.8));
		recovered + self.bend * (std::f32::consts::TAU * 0.8 * share).sin() * smoothstep(0.1, 0.45, share)
	}

	/// The axis from the foot to the base of the crown; `rng` shapes the meander.
	pub fn axis(&self, rng: &mut FloraRng) -> TrunkAxis {
		let steps = (self.height / AXIS_STEP).ceil().max(2.0) as usize;
		let step = self.height / steps as f32;
		let phase = Vec2::new(rng.range(0.0, 6.283), rng.range(0.0, 6.283));
		let wavelength = rng.range(3.5, 6.0);
		let ripple = rng.range(1.2, 1.9);
		let mut point = Vec3::ZERO;
		let mut ring = 0.0;
		let mut axis = TrunkAxis { points: Vec::new(), tangents: Vec::new(), radii: Vec::new(), lengths: Vec::new(), rings: Vec::new() };
		for index in 0..=steps {
			let s = index as f32 * step;
			let angle = self.angle_at(s);
			let k = s / wavelength * 6.283;
			let wander = Vec2::new((k + phase.x).sin() + 0.4 * (k * 2.3 + phase.y).sin(), (k * 0.7 + phase.y).sin() + 0.35 * (k * ripple * 2.0 + phase.x).sin());
			let meander = self.wobble / self.height.max(1.0) * wander;
			let tangent = Vec3::new(angle.sin() + meander.x, angle.cos(), meander.y).normalize();
			axis.points.push(point);
			axis.tangents.push(tangent);
			axis.radii.push(self.radius_at(s));
			axis.lengths.push(s);
			axis.rings.push(ring);
			ring += step / self.spacing_at(s);
			point += tangent * step;
		}
		axis
	}

	/// Leaf-scar ring spacing at arc length `s`, metres: wide low down, close under the crown.
	pub fn spacing_at(&self, s: f32) -> f32 {
		let share = (s / self.height).clamp(0.0, 1.0);
		(self.ring_spacing[0] + (self.ring_spacing[1] - self.ring_spacing[0]) * share.powf(1.4)).max(0.02)
	}
}

impl TrunkSurface {
	pub fn new(rng: &mut FloraRng) -> Self {
		Self {
			lobe_phase: [rng.range(0.0, 6.283), rng.range(0.0, 6.283), rng.range(0.0, 6.283)],
			tilt_phase: rng.range(0.0, 6.283),
			tilt_drift: rng.range(0.6, 1.3) * rng.signed().signum(),
			wave_phase: rng.range(0.0, 6.283),
			strength_seed: rng.next_u32(),
		}
	}

	/// Offset of the ring coordinate round the trunk: the scars are tilted, and the tilt turns
	/// slowly along the trunk; a small waviness on top.
	pub fn ring_offset(&self, s: f32, theta: f32) -> f32 {
		let tilt = 0.13 + 0.07 * (s * 1.7 + self.tilt_phase).sin();
		let towards = self.tilt_phase + s * self.tilt_drift;
		let wave = 0.045 * (2.0 * theta + self.wave_phase + s * 2.3).sin() + 0.025 * (5.0 * theta + self.wave_phase * 1.7).sin();
		tilt * (theta - towards).cos() + wave
	}

	/// Depth of ring `index` relative to the mean: some scars are deep, some nearly worn away.
	fn ring_strength(&self, index: f32) -> f32 {
		0.45 + 0.8 * hash_unit((index as i32 as u32).wrapping_mul(0x9e37_79b9) ^ self.strength_seed)
	}

	/// Modelled scar relief for ring coordinate `ring`, metres per metre of `scar_depth`.
	pub fn scar_relief(&self, ring: f32) -> f32 {
		let index = ring.floor();
		let f = ring - index;
		let strength = self.ring_strength(index) + (self.ring_strength(index + 1.0) - self.ring_strength(index)) * smoothstep(0.75, 1.0, f);
		scar_profile(f) * strength
	}

	/// Lobes of the bole round the foot, share of the base radius.
	fn lobes(&self, s: f32, theta: f32, params: &TrunkParams) -> f32 {
		let fade = (-s.max(0.0) / (params.flare_height * 0.9).max(0.05)).exp();
		let p = self.lobe_phase;
		fade * (0.16 * (5.0 * theta + p[0]).sin() + 0.1 * (8.0 * theta + p[1]).sin() + 0.06 * (13.0 * theta + p[2]).sin())
	}

	/// Radius of the surface at arc length `s` and angle `theta`, with the ring relief weighted by
	/// `relief` (0: smooth). Also returns the ring coordinate there.
	pub fn radius(&self, params: &TrunkParams, axis: &TrunkAxis, s: f32, theta: f32, relief: f32) -> (f32, f32) {
		let ring = axis.ring_at(s) + self.ring_offset(s, theta);
		let lobes = 1.0 + self.lobes(s, theta, params);
		let scars = if relief > 0.0 && s > 0.0 { relief * params.scar_depth * self.scar_relief(ring) } else { 0.0 };
		(params.radius_at(s) * lobes + scars, ring)
	}
}

impl TrunkAxis {
	pub fn top(&self) -> Vec3 {
		*self.points.last().unwrap()
	}

	pub fn top_tangent(&self) -> Vec3 {
		*self.tangents.last().unwrap()
	}

	fn sample(&self, s: f32) -> (usize, f32) {
		let length = self.length();
		let position = (s.clamp(0.0, length) / length) * (self.points.len() - 1) as f32;
		let index = (position.floor() as usize).min(self.points.len() - 2);
		(index, position - index as f32)
	}

	/// Point and radius at arc length `s` (clamped).
	pub fn at(&self, s: f32) -> (Vec3, f32) {
		let (index, blend) = self.sample(s);
		let point = self.points[index].lerp(self.points[index + 1], blend);
		let radius = self.radii[index] + (self.radii[index + 1] - self.radii[index]) * blend;
		(point, radius)
	}

	/// Point and tangent at arc length `s`; below the foot the axis goes on straight.
	pub fn frame(&self, s: f32) -> (Vec3, Vec3) {
		if s < 0.0 {
			return (self.points[0] + self.tangents[0] * s, self.tangents[0]);
		}
		let (index, blend) = self.sample(s);
		let point = self.points[index].lerp(self.points[index + 1], blend);
		(point, self.tangents[index].lerp(self.tangents[index + 1], blend).normalize())
	}

	/// Leaf-scar ring coordinate at arc length `s` (below the foot it runs on backwards).
	pub fn ring_at(&self, s: f32) -> f32 {
		if s < 0.0 {
			return s / AXIS_STEP * (self.rings[1] - self.rings[0]);
		}
		let (index, blend) = self.sample(s);
		self.rings[index] + (self.rings[index + 1] - self.rings[index]) * blend
	}

	pub fn length(&self) -> f32 {
		*self.lengths.last().unwrap()
	}
}

/// Vertex rings along the trunk: dense where the scars are modelled and in the bole, sparser up.
fn stations(params: &TrunkParams, length: f32, detail: TrunkDetail) -> Vec<(f32, f32)> {
	let mut stations = Vec::new();
	let mut s = -BURIED;
	while s < length {
		let per_ring = if detail.relief_rings > 0.0 {
			let fade = smoothstep(detail.relief_height, detail.relief_height + 2.5, s);
			detail.relief_rings + (2.0 - detail.relief_rings) * fade
		} else {
			0.0
		};
		let relief = smoothstep(2.5, 6.0, per_ring);
		stations.push((s, relief));
		let near_foot = 1.0 + 3.0 * (-s.max(0.0) / params.flare_height.max(0.1)).exp();
		let mut step = 1.0 / (detail.rings_per_metre * near_foot);
		if per_ring > 0.0 {
			step = step.min(params.spacing_at(s.max(0.0)) / per_ring);
		}
		s += if s < 0.0 { BURIED * 0.5 } else { step };
	}
	stations.push((length, 0.0));
	stations
}

/// Appends the trunk surface: a seamed tube along the axis, from below the sand to a closed top
/// under the crown. Param = ring coordinate, across = angle round (0..1), extra = height share.
pub fn build_trunk(mesh: &mut MeshBuilder, params: &TrunkParams, axis: &TrunkAxis, surface: &TrunkSurface, detail: TrunkDetail, tint: Vec3) {
	let length = axis.length();
	let stations = stations(params, length, detail);
	let sides = detail.sides.max(3);
	let first = mesh.vertices.len() as u32;
	let mut reference = Vec3::Z;
	const DS: f32 = 0.02;
	let dtheta = std::f32::consts::TAU / (sides as f32 * 4.0);
	for &(station, relief) in &stations {
		let (point, tangent) = axis.frame(station);
		// Parallel transport of the frame keeps the seam from twisting.
		let side = (reference - tangent * reference.dot(tangent)).normalize_or(Vec3::Z);
		let binormal = tangent.cross(side);
		reference = side;
		let share = (station / length).clamp(0.0, 1.0);
		let collar = station > length - params.collar;
		let material = if collar { Material::Fibre } else { Material::Bark };
		for side_index in 0..=sides {
			let around = side_index as f32 / sides as f32;
			let theta = around * std::f32::consts::TAU;
			let radial = side * theta.cos() + binormal * theta.sin();
			let around_dir = binormal * theta.cos() - side * theta.sin();
			let (radius, ring) = surface.radius(params, axis, station, theta, relief);
			let slope = (surface.radius(params, axis, station + DS, theta, relief).0 - surface.radius(params, axis, station - DS, theta, relief).0) / (2.0 * DS);
			let turn = (surface.radius(params, axis, station, theta + dtheta, relief).0 - surface.radius(params, axis, station, theta - dtheta, relief).0)
				/ (2.0 * dtheta * radius.max(0.01));
			let normal = (radial - tangent * slope - around_dir * turn).normalize();
			// Damp sand darkens the foot; the bole's hollows see less of the sky.
			let foot_shade = 0.5 + 0.5 * smoothstep(-0.1, 0.7, station);
			mesh.vertex(&VertexInput {
				position: point + radial * radius,
				normal,
				material,
				param: ring,
				across: around,
				occlusion: foot_shade,
				wind: Wind { sway: share, branch: 0.0, flutter: 0.0, phase: 0.0 },
				tint,
				extra: share,
			});
		}
	}
	mesh.seamed_tube(first, stations.len() as u32, sides);

	// Cap under the crown, hidden by the leaf bases but closing the silhouette from below.
	let top = axis.top();
	let centre = mesh.vertex(&VertexInput {
		position: top + axis.top_tangent() * 0.05,
		normal: axis.top_tangent(),
		material: Material::Fibre,
		param: axis.ring_at(length),
		across: 0.0,
		occlusion: 0.6,
		wind: Wind { sway: 1.0, ..Wind::default() },
		tint,
		extra: 1.0,
	});
	let last_ring = first + (stations.len() as u32 - 1) * (sides + 1);
	for side_index in 0..sides {
		mesh.triangle(last_ring + side_index, last_ring + side_index + 1, centre);
	}
}
