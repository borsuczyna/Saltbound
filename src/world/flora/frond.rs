//! A pinnate palm frond (Cocos nucifera): a stout petiole, then a rachis that arches out and bends
//! down under its own weight, with a dense row of long, ribbon-like leaflets on either side
//! (about a hundred a side on a real frond, fewer but as much leaf here). The leaflets leave the
//! rachis pointing forwards, rise in a V on young fronds and fall in an inverted V on old ones,
//! and hang towards their tips; the longest grow in the lower middle of the frond. Each leaflet
//! is folded along its midrib (induplicate, a V in cross-section) at the nearest level, so one
//! half catches the sun while the other glows with the light through it. Dry fronds keep the
//! shape but hang steeply, brown, with leaflets lost and curled. Every leaflet is its own strip.

use glam::Vec3;

use super::mesh::{Material, MeshBuilder, VertexInput, Wind};
use super::random::FloraRng;

#[derive(Clone, Copy, Debug)]
pub struct FrondParams {
	/// Length of the whole frond along the rachis, metres.
	pub length: f32,
	/// Share of the length without leaflets.
	pub petiole: f32,
	/// Angle of the rachis above the horizontal where it leaves the crown, radians.
	pub elevation: f32,
	/// How far the rachis bends down by its tip, radians.
	pub droop: f32,
	/// Sideways curl of the rachis, radians (signed).
	pub curl: f32,
	/// Azimuth the frond points to, radians from +X towards +Z.
	pub heading: f32,
	/// Longest leaflet, metres, and its width.
	pub leaflet_length: f32,
	pub leaflet_width: f32,
	/// Angle between leaflet and rachis, radians (pi/2 straight out, small for a closed spear).
	pub leaflet_angle: f32,
	/// Fold of the leaflets down from the frond's plane, radians: negative raises them into a V.
	pub fold: f32,
	/// Fold of every leaflet along its midrib, radians (each half rises by it).
	pub crease: f32,
	/// Hang of the leaflet tips, as a share of their length.
	pub hang: f32,
	/// Share of leaflets that are missing or torn off.
	pub ragged: f32,
	pub dry: bool,
	/// Colour multiplier of this frond.
	pub tint: Vec3,
	/// Height share of the trunk the frond hangs on (the whole palm sways with it).
	pub sway: f32,
	/// Ambient occlusion at the frond's base (inside the crown).
	pub inner_shade: f32,
}

/// Detail of the frond mesh at one level of detail.
#[derive(Clone, Copy, Debug)]
pub struct FrondDetail {
	/// Leaflets on each side of the rachis.
	pub leaflets: u32,
	/// Segments along one leaflet.
	pub leaflet_segments: u32,
	/// Segments along the rachis.
	pub rachis_segments: u32,
	/// Leaflets drawn wider to keep the cover with fewer of them.
	pub widen: f32,
	/// Rachis as a three-sided prism (true) or a flat vertical ribbon.
	pub solid_rachis: bool,
	/// Leaflets folded along the midrib (two strips a leaflet) or flat with bent normals.
	pub folded: bool,
}

/// Point and frame of the rachis at share `t` of its length.
struct RachisPoint {
	position: Vec3,
	tangent: Vec3,
	/// Horizontal-ish, to the frond's right.
	side: Vec3,
	/// Upper face of the frond.
	up: Vec3,
}

struct Rachis {
	points: Vec<RachisPoint>,
}

impl Rachis {
	fn build(base: Vec3, params: &FrondParams, segments: u32) -> Self {
		let heading = Vec3::new(params.heading.cos(), 0.0, params.heading.sin());
		let across = Vec3::new(-heading.z, 0.0, heading.x);
		let step = params.length / segments as f32;
		let mut position = base;
		let mut points = Vec::new();
		for index in 0..=segments {
			let t = index as f32 / segments as f32;
			let pitch = params.elevation - params.droop * t.powf(1.6);
			let yaw = params.curl * t * t;
			let flat = heading * yaw.cos() + across * yaw.sin();
			let tangent = (flat * pitch.cos() + Vec3::Y * pitch.sin()).normalize();
			let side = tangent.cross(Vec3::Y).normalize_or(across);
			let up = side.cross(tangent).normalize();
			points.push(RachisPoint { position, tangent, side, up });
			position += tangent * step;
		}
		Self { points }
	}

	fn at(&self, t: f32) -> RachisPoint {
		let position = t.clamp(0.0, 1.0) * (self.points.len() - 1) as f32;
		let index = (position.floor() as usize).min(self.points.len() - 2);
		let blend = position - index as f32;
		let a = &self.points[index];
		let b = &self.points[index + 1];
		let tangent = a.tangent.lerp(b.tangent, blend).normalize();
		let side = a.side.lerp(b.side, blend).normalize();
		RachisPoint { position: a.position.lerp(b.position, blend), tangent, side, up: side.cross(tangent).normalize() }
	}
}

/// Leaflet length along the frond: short at the base, longest in the lower middle, short at the tip.
fn leaflet_profile(u: f32) -> f32 {
	let rise = (u / 0.18).clamp(0.0, 1.0).powf(0.6);
	let fall = 1.0 - 0.72 * ((u - 0.35) / 0.65).clamp(0.0, 1.0).powf(1.4);
	(0.35 + 0.65 * rise) * fall
}

pub fn build_frond(mesh: &mut MeshBuilder, base: Vec3, params: &FrondParams, detail: &FrondDetail, rng: &mut FloraRng) {
	let rachis = Rachis::build(base, params, detail.rachis_segments);
	build_rachis(mesh, &rachis, params, detail);
	// Short fronds (the spear, young palms) carry fewer leaflets.
	let leaflets = ((detail.leaflets as f32 * (params.length / 5.0).clamp(0.45, 1.1)).round() as u32).max(4);
	for side in [-1.0f32, 1.0] {
		for index in 0..leaflets {
			let mut leaflet_rng = rng.fork(index * 2 + (side > 0.0) as u32);
			if leaflet_rng.chance(params.ragged) {
				continue;
			}
			let jitter = leaflet_rng.range(-0.35, 0.35);
			let u = ((index as f32 + 0.5 + jitter) / leaflets as f32).clamp(0.0, 1.0);
			let t = params.petiole + (1.0 - params.petiole) * u;
			build_leaflet(mesh, &rachis, params, detail, side, t, u, &mut leaflet_rng);
		}
	}
}

/// Radius of the rachis at share `t`: a stout petiole that clasps the crown, thinning to the tip.
fn rachis_radius(t: f32, params: &FrondParams) -> f32 {
	let base = (-t / params.petiole.max(0.05) * 2.2).exp();
	(0.028 + 0.05 * base) * (1.0 - 0.78 * t) * (params.length / 5.0).clamp(0.35, 1.2)
}

fn build_rachis(mesh: &mut MeshBuilder, rachis: &Rachis, params: &FrondParams, detail: &FrondDetail) {
	let material = if params.dry { Material::DryLeaf } else { Material::Rachis };
	let sides: u32 = if detail.solid_rachis { 3 } else { 2 };
	let first = mesh.vertices.len() as u32;
	let count = rachis.points.len() as u32;
	for (index, point) in rachis.points.iter().enumerate() {
		let t = index as f32 / (count - 1) as f32;
		let radius = rachis_radius(t, params);
		for corner in 0..sides {
			let offset = if sides == 3 {
				let angle = corner as f32 / 3.0 * std::f32::consts::TAU + std::f32::consts::FRAC_PI_2;
				point.side * angle.cos() + point.up * angle.sin()
			} else {
				// A vertical blade: seen from the side it shows the rachis, from above it is thin.
				point.up * (corner as f32 * 2.0 - 1.0) * 0.6
			};
			let normal = if sides == 3 { offset } else { point.side };
			mesh.vertex(&VertexInput {
				position: point.position + offset * radius,
				normal,
				material,
				param: t,
				across: 0.5,
				occlusion: params.inner_shade + (1.0 - params.inner_shade) * t.sqrt(),
				wind: Wind { sway: params.sway, branch: t, flutter: 0.0, phase: 0.0 },
				tint: params.tint,
				extra: (t / params.petiole.max(0.05)).min(1.0),
			});
		}
	}
	if sides == 3 {
		mesh.tube(first, count, 3);
	} else {
		mesh.ribbon(first, count);
	}
}

#[allow(clippy::too_many_arguments)]
fn build_leaflet(
	mesh: &mut MeshBuilder,
	rachis: &Rachis,
	params: &FrondParams,
	detail: &FrondDetail,
	side: f32,
	t: f32,
	u: f32,
	rng: &mut FloraRng,
) {
	let frame = rachis.at(t);
	let length = params.leaflet_length * leaflet_profile(u) * rng.range(0.85, 1.12);
	let curled = params.dry && rng.chance(0.35);
	let width = params.leaflet_width * detail.widen * (0.75 + 0.25 * leaflet_profile(u)) * if curled { 0.45 } else { 1.0 };

	// Out from the rachis and forwards, raised into a V (fold < 0) or let down, a little irregular.
	let angle = params.leaflet_angle + rng.range(-0.12, 0.12);
	let fold = params.fold * (0.8 + 0.4 * u) + rng.range(-0.08, 0.08);
	let outward = (frame.side * side * angle.sin() + frame.tangent * angle.cos()).normalize();
	let start = (outward * fold.cos() - frame.up * fold.sin()).normalize();
	let hang = params.hang * (0.7 + 0.6 * u) * rng.range(0.8, 1.25);
	// Leaflet plane: spanned by its direction and the rachis.
	let across = (frame.tangent - start * frame.tangent.dot(start)).normalize_or(frame.up);

	let material = if params.dry { Material::DryLeaf } else { Material::Leaf };
	let phase = rng.unit();
	let shade = params.inner_shade + (1.0 - params.inner_shade) * t.powf(0.7);
	let tint = params.tint * (0.9 + 0.2 * rng.unit());
	let crease = (params.crease + rng.range(-0.1, 0.1)) * if curled { 2.2 } else { 1.0 };
	let base = frame.position + start * (0.6 * rachis_radius(t, params));
	let segments = detail.leaflet_segments.max(1);
	// Folded: edge, midrib, midrib, edge (the midrib split so each half keeps its own normal).
	let edges: &[(f32, f32)] = if detail.folded { &[(-1.0, -1.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)] } else { &[(-1.0, -1.0), (1.0, 1.0)] };
	let row_size = edges.len() as u32;
	let first = mesh.vertices.len() as u32;
	let mut position = base;
	let step = length / segments as f32;
	// The upper face is chosen once: a leaflet hanging steeply must not flip over along its length.
	let upper = if across.cross(start).y < 0.0 { -1.0 } else { 1.0 };
	for row in 0..=segments {
		let q = row as f32 / segments as f32;
		// Gravity pulls the leaflet down along its length.
		let direction = (start + Vec3::NEG_Y * hang * q * 2.0).normalize();
		let normal = across.cross(direction).normalize() * upper;
		// Narrow at the stalk, widest a third along, drawn out to a point.
		let profile = (q * 7.0 + 0.25).min(1.0) * (1.0 - q).powf(0.55);
		let half = 0.5 * width * profile.max(0.04);
		// The fold opens towards the tip.
		let fold = crease * (1.0 - 0.45 * q);
		for &(edge, half_side) in edges {
			let half_normal = if detail.folded {
				(normal * fold.cos() - across * half_side * fold.sin()).normalize()
			} else {
				// Flat strip: the normals bend as if it were folded.
				(normal - across * edge * fold.sin() * 0.8).normalize()
			};
			let rise = if detail.folded { edge.abs() * half * fold.sin() } else { 0.0 };
			let spread = if detail.folded { fold.cos() } else { 1.0 };
			mesh.vertex(&VertexInput {
				position: position + across * (edge * half * spread) + normal * rise,
				normal: half_normal,
				material,
				param: t,
				across: 0.5 + 0.5 * edge,
				occlusion: shade,
				wind: Wind { sway: params.sway, branch: t, flutter: q, phase },
				tint,
				extra: q,
			});
		}
		position += direction * step;
	}
	for row in 0..segments {
		let a = first + row * row_size;
		let b = a + row_size;
		for strip in (0..row_size).step_by(2) {
			mesh.quad(a + strip, a + strip + 1, b + strip, b + strip + 1);
		}
	}
}
