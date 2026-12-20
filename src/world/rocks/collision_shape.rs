//! The exact surface of every rock archetype on the CPU, for the rigid-body world (`src/physics`).
//!
//! `shape_distance` is a line-by-line twin of `rockShapeDistance` in `shaders/rocks/rock_shape.glsl`
//! (lobes, facet polytope, flat base, lumps, fine relief, pits, cracks), so the bodies collide with
//! what the distance atlas draws. `ArchetypeSurface` turns it into a closed triangle mesh: every
//! vertex of a subdivided icosahedron is brought in from outside along its ray from the local
//! origin until it meets the outer surface. Joints may cut through the origin itself, so the
//! vertices are never pushed out from there. Fixed boulders collide with that mesh as it is; loose
//! rocks use its convex hull (see `physics::hull`).

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use super::archetypes::{RockArchetype, ARCHETYPES};
use super::shape_noise::{fbm, gradient_noise, hash3};

/// Subdivisions of the icosahedron: 642 vertices and 1280 triangles per archetype.
const SUBDIVISIONS: usize = 3;
const SEARCH_STEPS: usize = 96;
const BISECTIONS: usize = 14;
const MAX_FACETS: usize = 16;

fn smooth_min(a: f32, b: f32, radius: f32) -> f32 {
	let blend = (0.5 + 0.5 * (b - a) / radius).clamp(0.0, 1.0);
	b + (a - b) * blend - radius * blend * (1.0 - blend)
}

fn smooth_max(a: f32, b: f32, radius: f32) -> f32 {
	-smooth_min(-a, -b, radius)
}

/// Approximate ellipsoid distance (bounded gradient, exact on the surface).
fn ellipsoid_distance(point: Vec3, radii: Vec3) -> f32 {
	let scaled = (point / radii).length();
	let gradient = (point / (radii * radii)).length();
	scaled * (scaled - 1.0) / gradient.max(1.0e-6)
}

/// Support distance of the lobe union along a unit direction.
fn lobe_support(archetype: &RockArchetype, direction: Vec3) -> f32 {
	archetype
		.lobes
		.iter()
		.take(6)
		.map(|lobe| Vec3::from(lobe.center).dot(direction) + (Vec3::from(lobe.radii) * direction).length())
		.fold(-1.0e3, f32::max)
}

/// Unit normal of facet plane `index`, spread over the sphere by a seeded Fibonacci lattice.
fn facet_normal(index: usize, count: usize, seed: f32) -> Vec3 {
	let jitter = hash3(IVec3::new(index as i32, (seed * 977.0) as i32, 17)) - 0.5;
	let height = 1.0 - (index as f32 + 0.5) / count as f32 * 2.0;
	let ring = (1.0 - height * height).max(0.0).sqrt();
	let angle = index as f32 * 2.399_963_2 + seed * 6.283_185_3;
	let direction = Vec3::new(angle.cos() * ring, height, angle.sin() * ring);
	(direction + jitter * 0.55).normalize()
}

fn lobe_distance(archetype: &RockArchetype, point: Vec3) -> f32 {
	let mut body = 1.0e3;
	for lobe in archetype.lobes.iter().take(6) {
		let offset = point - Vec3::from(lobe.center);
		body = smooth_min(body, ellipsoid_distance(offset, Vec3::from(lobe.radii)), archetype.blend_radius);
	}
	body
}

fn facet_distance(archetype: &RockArchetype, point: Vec3) -> f32 {
	let count = (archetype.facet_count as usize).min(MAX_FACETS);
	let seed = archetype.seed;
	let mut polytope = -1.0e3f32;
	for facet in 0..count {
		let normal = facet_normal(facet, count, seed);
		let inset = archetype.facet_inset * (0.55 + 0.9 * hash3(IVec3::new(facet as i32, 3, (seed * 131.0) as i32)).x);
		let offset = lobe_support(archetype, normal) - inset;
		polytope = polytope.max(point.dot(normal) - offset);
	}
	polytope
}

fn crack_carve(archetype: &RockArchetype, point: Vec3, mut body: f32) -> f32 {
	for (index, crack) in archetype.cracks.iter().take(3).enumerate() {
		let normal = Vec3::from(crack.normal).normalize();
		let offset = index as f32;
		let wander = gradient_noise(point * 3.1 + offset * 7.3) * crack.wobble
			+ gradient_noise(point * 9.7 + offset * 3.1) * crack.wobble * 0.25;
		let across = point.dot(normal) - crack.offset + wander;
		let width = crack.half_width * (0.65 + 0.7 * (0.5 + 0.5 * gradient_noise(point * 4.3 + 19.0)));
		let slot = (across.abs() - width).max(-(body + crack.depth));
		body = smooth_max(body, -slot, crack.shoulder);
	}
	body
}

/// Signed distance in local units, as baked into the atlas (`rockShapeDistance`).
pub fn shape_distance(archetype: &RockArchetype, point: Vec3) -> f32 {
	crack_carve(archetype, point, uncracked_distance(archetype, point))
}

/// The rock before its joints are cut.
fn uncracked_distance(archetype: &RockArchetype, point: Vec3) -> f32 {
	let mut body = lobe_distance(archetype, point);
	if archetype.facet_count > 0 {
		body = smooth_max(body, facet_distance(archetype, point), archetype.facet_rounding);
	}
	body = smooth_max(body, archetype.base_height - point.y, 0.05);

	let seeded = point + archetype.seed * Vec3::new(13.1, 7.7, 3.3);
	body += archetype.lump_amplitude * fbm(seeded, archetype.lump_wavelength, 3);
	body += archetype.fine_relief * fbm(seeded + 41.0, 0.09, 3);

	for (index, pit) in archetype.pits.iter().take(4).enumerate() {
		let wobble = 1.0 + 0.25 * gradient_noise(point * 11.0 + index as f32);
		body = smooth_max(body, -((point - Vec3::from(pit.center)).length() - pit.radius * wobble), 0.035);
	}
	body
}

/// Closed surface mesh of one archetype in local units, outward winding.
pub struct ArchetypeSurface {
	pub vertices: Vec<Vec3>,
	pub indices: Vec<[u32; 3]>,
}

/// The surfaces of all archetypes, built once at start-up.
pub struct CollisionShapes {
	pub surfaces: Vec<ArchetypeSurface>,
}

impl CollisionShapes {
	pub fn build() -> Self {
		let (directions, indices) = icosphere(SUBDIVISIONS);
		let surfaces = ARCHETYPES
			.iter()
			.map(|archetype| {
				let vertices = directions.par_iter().map(|&direction| surface_along(archetype, direction)).collect();
				ArchetypeSurface { vertices, indices: indices.clone() }
			})
			.collect();
		Self { surfaces }
	}
}

/// Where the ray from the local origin along `direction` leaves the rock for the last time: the
/// first rock met when coming in from outside the archetype's box. A ray that runs inside a joint
/// all the way to the origin takes the rock as if the joint were closed there.
fn surface_along(archetype: &RockArchetype, direction: Vec3) -> Vec3 {
	march_in(|point| shape_distance(archetype, point), direction)
		.or_else(|| march_in(|point| uncracked_distance(archetype, point), direction))
		.unwrap_or(Vec3::ZERO)
}

fn march_in(distance: impl Fn(Vec3) -> f32, direction: Vec3) -> Option<Vec3> {
	let reach = 3.0f32.sqrt();
	let step = reach / SEARCH_STEPS as f32;
	let mut outside = reach;
	let mut inside = None;
	for index in (0..SEARCH_STEPS).rev() {
		let travel = index as f32 * step;
		if distance(direction * travel) < 0.0 {
			inside = Some(travel);
			break;
		}
		outside = travel;
	}
	let mut inside = inside?;
	for _ in 0..BISECTIONS {
		let middle = 0.5 * (inside + outside);
		if distance(direction * middle) >= 0.0 {
			outside = middle;
		} else {
			inside = middle;
		}
	}
	Some(direction * outside)
}

/// Unit icosahedron subdivided `levels` times: vertex directions and outward triangles.
fn icosphere(levels: usize) -> (Vec<Vec3>, Vec<[u32; 3]>) {
	let t = (1.0 + 5.0f32.sqrt()) / 2.0;
	let mut vertices: Vec<Vec3> = [
		[-1.0, t, 0.0],
		[1.0, t, 0.0],
		[-1.0, -t, 0.0],
		[1.0, -t, 0.0],
		[0.0, -1.0, t],
		[0.0, 1.0, t],
		[0.0, -1.0, -t],
		[0.0, 1.0, -t],
		[t, 0.0, -1.0],
		[t, 0.0, 1.0],
		[-t, 0.0, -1.0],
		[-t, 0.0, 1.0],
	]
	.iter()
	.map(|&corner| Vec3::from(corner).normalize())
	.collect();
	let mut triangles: Vec<[u32; 3]> = vec![
		[0, 11, 5],
		[0, 5, 1],
		[0, 1, 7],
		[0, 7, 10],
		[0, 10, 11],
		[1, 5, 9],
		[5, 11, 4],
		[11, 10, 2],
		[10, 7, 6],
		[7, 1, 8],
		[3, 9, 4],
		[3, 4, 2],
		[3, 2, 6],
		[3, 6, 8],
		[3, 8, 9],
		[4, 9, 5],
		[2, 4, 11],
		[6, 2, 10],
		[8, 6, 7],
		[9, 8, 1],
	];

	for _ in 0..levels {
		let mut midpoints = std::collections::HashMap::new();
		let mut midpoint = |a: u32, b: u32, vertices: &mut Vec<Vec3>| -> u32 {
			let key = (a.min(b), a.max(b));
			*midpoints.entry(key).or_insert_with(|| {
				vertices.push((vertices[a as usize] + vertices[b as usize]).normalize());
				(vertices.len() - 1) as u32
			})
		};
		let mut finer = Vec::with_capacity(triangles.len() * 4);
		for [a, b, c] in triangles {
			let ab = midpoint(a, b, &mut vertices);
			let bc = midpoint(b, c, &mut vertices);
			let ca = midpoint(c, a, &mut vertices);
			finer.extend_from_slice(&[[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
		}
		triangles = finer;
	}
	(vertices, triangles)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn icosphere_is_closed_and_outward() {
		let (vertices, triangles) = icosphere(2);
		assert_eq!(vertices.len(), 162);
		let mut volume = 0.0;
		for [a, b, c] in &triangles {
			let (a, b, c) = (vertices[*a as usize], vertices[*b as usize], vertices[*c as usize]);
			volume += a.dot(b.cross(c)) / 6.0;
		}
		assert!(volume > 3.9 && volume < 4.19, "volume {volume}");
	}

	#[test]
	fn surfaces_lie_on_the_rock() {
		let shapes = CollisionShapes::build();
		for (archetype, surface) in ARCHETYPES.iter().zip(&shapes.surfaces) {
			let far = surface.vertices.iter().map(|v| v.length()).fold(0.0, f32::max);
			assert!(far > 0.3, "{}", archetype.name);
			let on = surface.vertices.iter().filter(|v| shape_distance(archetype, **v).abs() < 0.01).count();
			assert!(on * 20 >= surface.vertices.len() * 19, "{} {on}", archetype.name);
			assert!(surface.vertices.iter().all(|v| v.length() > 0.05), "{}", archetype.name);
		}
	}
}
