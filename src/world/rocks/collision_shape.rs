//! CPU collision shapes of the rock archetypes for the rigid-body simulation of thrown rocks.
//!
//! The GPU distance field (`shaders/rocks/rock_shape.glsl`) is built from smoothly united
//! ellipsoid lobes, a facet polytope, a flat base, lumps, pits and cracks. The CPU keeps the parts
//! that decide how a rock rests and rolls - the lobe union and the flat base - which matches the
//! rendered surface to within the facet inset (a few centimetres on a large rock, millimetres on
//! the liftable cobbles).

use glam::Vec3;

use super::archetypes::{RockArchetype, ARCHETYPES};

/// Contact points per archetype, spread over the surface by a Fibonacci lattice.
const CONTACT_POINT_COUNT: usize = 72;
const BASE_ROUNDING: f32 = 0.05;
const SURFACE_SEARCH_STEPS: usize = 64;
const SURFACE_BISECTIONS: usize = 12;

fn smooth_min(a: f32, b: f32, radius: f32) -> f32 {
	let blend = (0.5 + 0.5 * (b - a) / radius).clamp(0.0, 1.0);
	b + (a - b) * blend - radius * blend * (1.0 - blend)
}

fn smooth_max(a: f32, b: f32, radius: f32) -> f32 {
	-smooth_min(-a, -b, radius)
}

fn ellipsoid_distance(point: Vec3, radii: Vec3) -> f32 {
	let scaled = (point / radii).length();
	let gradient = (point / (radii * radii)).length();
	scaled * (scaled - 1.0) / gradient.max(1.0e-6)
}

/// Approximate signed distance (local units) to the lobe union cut by the flat base.
pub fn local_distance(archetype: &RockArchetype, point: Vec3) -> f32 {
	let mut body = 1.0e3;
	for lobe in archetype.lobes.iter().take(6) {
		let offset = point - Vec3::from(lobe.center);
		body = smooth_min(body, ellipsoid_distance(offset, Vec3::from(lobe.radii)), archetype.blend_radius);
	}
	smooth_max(body, archetype.base_height - point.y, BASE_ROUNDING)
}

/// Outward unit normal of `local_distance` (central differences).
pub fn local_normal(archetype: &RockArchetype, point: Vec3) -> Vec3 {
	let offset = 0.01;
	let sample = |delta: Vec3| local_distance(archetype, point + delta) - local_distance(archetype, point - delta);
	Vec3::new(sample(Vec3::X * offset), sample(Vec3::Y * offset), sample(Vec3::Z * offset)).normalize_or(Vec3::Y)
}

/// Surface points of every archetype (local units) and the mass properties the dynamics need.
pub struct CollisionShapes {
	pub points: Vec<Vec<Vec3>>,
}

impl CollisionShapes {
	pub fn build() -> Self {
		Self { points: ARCHETYPES.iter().map(surface_points).collect() }
	}
}

/// Surface points along Fibonacci directions from the local origin (inside every archetype).
fn surface_points(archetype: &RockArchetype) -> Vec<Vec3> {
	let golden_angle = std::f32::consts::PI * (3.0 - 5.0f32.sqrt());
	(0..CONTACT_POINT_COUNT)
		.filter_map(|index| {
			let height = 1.0 - (index as f32 + 0.5) / CONTACT_POINT_COUNT as f32 * 2.0;
			let ring = (1.0 - height * height).max(0.0).sqrt();
			let angle = index as f32 * golden_angle;
			let direction = Vec3::new(angle.cos() * ring, height, angle.sin() * ring);
			surface_along(archetype, direction)
		})
		.collect()
}

fn surface_along(archetype: &RockArchetype, direction: Vec3) -> Option<Vec3> {
	let reach = 3.0f32.sqrt();
	let step = reach / SURFACE_SEARCH_STEPS as f32;
	let mut inside = 0.0;
	let mut outside = None;
	for index in 1..=SURFACE_SEARCH_STEPS {
		let travel = index as f32 * step;
		if local_distance(archetype, direction * travel) >= 0.0 {
			outside = Some(travel);
			break;
		}
		inside = travel;
	}

	let mut outside = outside?;
	for _ in 0..SURFACE_BISECTIONS {
		let middle = 0.5 * (inside + outside);
		if local_distance(archetype, direction * middle) >= 0.0 {
			outside = middle;
		} else {
			inside = middle;
		}
	}
	Some(direction * outside)
}
