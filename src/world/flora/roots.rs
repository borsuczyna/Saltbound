//! The root plate of a coconut palm: a mat of thin adventitious roots (a palm has no thick
//! ones) leaving the swollen bole just above the sand and diving into it within a hand's breadth,
//! a few stouter ones reaching further, packed tightest on the side the trunk leans away from
//! (where they hold it). Local frame of the palm: foot at the origin.

use glam::Vec3;

use super::mesh::{Material, MeshBuilder, VertexInput, Wind};
use super::random::FloraRng;
use super::trunk::{TrunkAxis, TrunkParams, TrunkSurface};

/// Detail of the root plate.
#[derive(Clone, Copy, Debug)]
pub struct RootDetail {
	/// Thick and thin roots (0: none).
	pub thick: u32,
	pub thin: u32,
	pub sides: u32,
	pub segments: u32,
}

/// Depth below the foot where the roots end, metres.
const ROOT_DEPTH: f32 = 0.12;

pub fn build_roots(mesh: &mut MeshBuilder, params: &TrunkParams, axis: &TrunkAxis, surface: &TrunkSurface, detail: RootDetail, rng: &mut FloraRng) {
	let total = detail.thick + detail.thin;
	for index in 0..total {
		let thick = index < detail.thick;
		let mut root_rng = rng.fork(index);
		// Spread evenly round the bole with jitter; thin roots fill in between the thick ones.
		let count = if thick { detail.thick } else { detail.thin };
		let slot = if thick { index } else { index - detail.thick };
		let mut theta = (slot as f32 + root_rng.range(0.15, 0.85)) / count.max(1) as f32 * std::f32::consts::TAU;
		// More of them on the side away from the lean (local -X).
		theta += 0.35 * theta.sin() * root_rng.unit();
		let radius = if thick { root_rng.range(0.012, 0.02) } else { root_rng.range(0.006, 0.011) } * (params.base_radius / 0.17);
		let reach = if thick { root_rng.range(0.14, 0.3) } else { root_rng.range(0.05, 0.16) } * (params.base_radius / 0.17).sqrt();
		let start_s = root_rng.range(0.0, params.flare_height * if thick { 0.2 } else { 0.32 });
		build_root(mesh, params, axis, surface, detail, theta, start_s, radius, reach, &mut root_rng);
	}
}

#[allow(clippy::too_many_arguments)]
fn build_root(
	mesh: &mut MeshBuilder,
	params: &TrunkParams,
	axis: &TrunkAxis,
	surface: &TrunkSurface,
	detail: RootDetail,
	theta: f32,
	start_s: f32,
	radius: f32,
	reach: f32,
	rng: &mut FloraRng,
) {
	let (point, tangent) = axis.frame(start_s);
	let reference = (Vec3::Z - tangent * tangent.z).normalize_or(Vec3::Z);
	let binormal = tangent.cross(reference);
	let radial = reference * theta.cos() + binormal * theta.sin();
	let (trunk_radius, _) = surface.radius(params, axis, start_s, theta, 0.0);
	// Start a little inside the bark, so the root grows out of it.
	let start = point + radial * (trunk_radius - radius * 0.6);
	let out = Vec3::new(radial.x, 0.0, radial.z).normalize_or(Vec3::X);
	let drop = start.y + ROOT_DEPTH + rng.range(0.0, 0.08);
	let wander = Vec3::new(-out.z, 0.0, out.x) * rng.range(-0.25, 0.25) * reach;
	let segments = detail.segments.max(2);
	let sides = detail.sides.max(3);
	let tint = Vec3::splat(rng.range(0.85, 1.15)) * Vec3::new(1.0, rng.range(0.92, 1.02), rng.range(0.85, 1.0));
	let first = mesh.vertices.len() as u32;
	let path = |u: f32| start + out * (reach * u) + wander * (u * u) - Vec3::Y * (drop * u.powf(1.6));
	for row in 0..=segments {
		let u = row as f32 / segments as f32;
		let centre = path(u);
		let along = (path((u + 0.05).min(1.0)) - path((u - 0.05).max(0.0))).normalize_or(out);
		let side = along.cross(Vec3::Y).normalize_or(Vec3::Z);
		let up = side.cross(along).normalize();
		let r = radius * (1.0 - 0.55 * u) * (1.0 + 0.6 * (1.0 - u).powi(4));
		for corner in 0..=sides {
			let around = corner as f32 / sides as f32;
			let angle = around * std::f32::consts::TAU;
			let normal = side * angle.cos() + up * angle.sin();
			mesh.vertex(&VertexInput {
				position: centre + normal * r,
				normal,
				material: Material::Root,
				param: u,
				across: around,
				occlusion: 0.45 + 0.3 * (1.0 - u),
				wind: Wind::default(),
				tint,
				extra: 0.0,
			});
		}
	}
	mesh.seamed_tube(first, segments + 1, sides);
}
