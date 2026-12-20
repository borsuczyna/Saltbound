// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/hull.ts (and Engine.hull)

//! Convex shapes: mass properties, the points that touch sand, and what the solver can afford.

use glam::{DMat3, DVec3};
use rapier3d::math::Vector;

/// Largest number of hull vertices that Rapier and the sand contact have to deal with.
const MAX_VERTICES: usize = 40;
const MAX_CONTACTS: usize = 48;

/// Surface points that may touch sand: positions relative to the centre of mass (body axes),
/// outward unit normals and their share of the surface in square metres.
#[derive(Clone)]
pub struct ContactPoints {
	pub position: Vec<DVec3>,
	pub normal: Vec<DVec3>,
	pub area: Vec<f64>,
}

impl ContactPoints {
	pub fn count(&self) -> usize {
		self.position.len()
	}
}

/// A capsule of a body made of capsules (`capsule_shape`): its axis relative to the centre of mass,
/// metres.
#[derive(Clone, Copy, Debug)]
pub struct CapsulePart {
	pub from: DVec3,
	pub to: DVec3,
	pub radius: f64,
}

/// A convex body: vertices relative to its centre of mass, metres. A body made of capsules keeps a
/// closed (not convex) mesh of prisms around them here, for the sand, the water and its mass, and
/// collides as the capsules.
#[derive(Clone)]
pub struct BodyShape {
	pub vertices: Vec<DVec3>,
	pub indices: Vec<[u32; 3]>,
	/// Per triangle: unit normal and area.
	pub faces: Vec<(DVec3, f64)>,
	pub volume: f64,
	/// Centre of mass in the frame of the input points.
	pub com: DVec3,
	/// Second moments for density 1 about the centre of mass.
	pub inertia: DMat3,
	/// Distance of the farthest vertex.
	pub radius: f64,
	/// Radius of the sphere with the same volume.
	pub mean_radius: f64,
	pub contact: ContactPoints,
	/// The capsules the solver collides instead of the convex hull of `vertices`; empty for a
	/// convex body.
	pub capsules: Vec<CapsulePart>,
}

/// Evenly spread directions (Fibonacci spiral).
pub fn directions(count: usize) -> Vec<DVec3> {
	(0..count)
		.map(|i| {
			let y = 1.0 - (2.0 * (i as f64 + 0.5)) / count as f64;
			let r = (1.0 - y * y).sqrt();
			let a = i as f64 * 2.399963229728653;
			DVec3::new(a.cos() * r, y, a.sin() * r)
		})
		.collect()
}

/// Keeps the points that stick out farthest in evenly spread directions.
pub fn thin(points: &[DVec3], max: usize) -> Vec<DVec3> {
	if points.len() <= max {
		return points.to_vec();
	}
	let mut keep: Vec<usize> = Vec::new();
	for direction in directions(max) {
		let mut best = 0;
		let mut far = f64::NEG_INFINITY;
		for (i, point) in points.iter().enumerate() {
			let s = point.dot(direction);
			if s > far {
				far = s;
				best = i;
			}
		}
		if !keep.contains(&best) {
			keep.push(best);
		}
	}
	keep.into_iter().map(|i| points[i]).collect()
}

/// Volume, centre and second moments of a closed mesh with density 1.
pub struct MassOf {
	pub volume: f64,
	pub com: DVec3,
	pub inertia: DMat3,
}

pub fn mass_of(vertices: &[DVec3], indices: &[[u32; 3]]) -> MassOf {
	// Relative to one vertex so distant meshes lose no precision.
	let origin = vertices[0];
	let mut volume = 0.0;
	let mut centre = DVec3::ZERO;
	let (mut xx, mut yy, mut zz, mut xy, mut xz, mut yz) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
	let sum = |p: f64, q: f64, r: f64, s: f64, u: f64, w: f64| (p + q + r) * (s + u + w) + p * s + q * u + r * w;
	for [ia, ib, ic] in indices {
		let a = vertices[*ia as usize] - origin;
		let b = vertices[*ib as usize] - origin;
		let d = vertices[*ic as usize] - origin;
		let det = a.dot(b.cross(d));
		volume += det / 6.0;
		centre += det * (a + b + d) / 24.0;
		let k = det / 120.0;
		xx += k * sum(a.x, b.x, d.x, a.x, b.x, d.x);
		yy += k * sum(a.y, b.y, d.y, a.y, b.y, d.y);
		zz += k * sum(a.z, b.z, d.z, a.z, b.z, d.z);
		xy += k * sum(a.x, b.x, d.x, a.y, b.y, d.y);
		xz += k * sum(a.x, b.x, d.x, a.z, b.z, d.z);
		yz += k * sum(a.y, b.y, d.y, a.z, b.z, d.z);
	}
	let c = centre / volume;
	xx -= volume * c.x * c.x;
	yy -= volume * c.y * c.y;
	zz -= volume * c.z * c.z;
	xy -= volume * c.x * c.y;
	xz -= volume * c.x * c.z;
	yz -= volume * c.y * c.z;
	let inertia = DMat3::from_cols(
		DVec3::new(yy + zz, -xy, -xz),
		DVec3::new(-xy, xx + zz, -yz),
		DVec3::new(-xz, -yz, xx + yy),
	);
	MassOf { volume, com: c + origin, inertia }
}

/// Builds the shape from hull vertices and outward triangles (any closed mesh: every triangle
/// outward). `grow` scales it about its centre, which gives back the volume lost by thinning out
/// vertices.
pub fn hull_shape(vertices: &[DVec3], triangles: &[[u32; 3]], grow: f64) -> BodyShape {
	let mut indices = triangles.to_vec();
	let mut mass = mass_of(vertices, &indices);
	if mass.volume < 0.0 {
		for triangle in &mut indices {
			triangle.swap(1, 2);
		}
		mass = mass_of(vertices, &indices);
	}
	let v: Vec<DVec3> = vertices.iter().map(|p| (*p - mass.com) * grow).collect();
	let radius = v.iter().map(|p| p.length()).fold(0.0, f64::max);
	let volume = mass.volume * grow.powi(3);
	let mean_radius = (3.0 * volume / (4.0 * std::f64::consts::PI)).cbrt();

	let n = v.len();
	let mut faces = Vec::with_capacity(indices.len());
	let mut normal = vec![DVec3::ZERO; n];
	let mut area = vec![0.0; n];
	struct Extra {
		position: DVec3,
		normal: DVec3,
		area: f64,
	}
	let mut extra: Vec<Extra> = Vec::new();
	for [ia, ib, ic] in &indices {
		let (a, b, c) = (v[*ia as usize], v[*ib as usize], v[*ic as usize]);
		let u = b - a;
		let w = c - a;
		let cross = u.cross(w);
		let l = cross.length();
		let s = l / 2.0;
		let face_normal = if l > 0.0 { cross / l } else { cross };
		faces.push((face_normal, s));
		let long = u.length().max(w.length()).max((w - u).length());
		// Large flat faces carry load in their middle too.
		let middle = long > 0.95 * mean_radius && s > 0.18 * mean_radius * mean_radius;
		if middle {
			extra.push(Extra { position: (a + b + c) / 3.0, normal: face_normal, area: s * 0.5 });
		}
		let share = (if middle { 0.5 } else { 1.0 }) * (s / 3.0);
		for i in [*ia, *ib, *ic] {
			area[i as usize] += share;
			normal[i as usize] += face_normal * share;
		}
	}
	extra.sort_by(|p, q| q.area.total_cmp(&p.area));
	extra.truncate(MAX_CONTACTS.saturating_sub(n));

	let mut contact = ContactPoints { position: v.clone(), normal: Vec::new(), area };
	contact.normal = normal.iter().map(|m| m.normalize_or(DVec3::Y)).collect();
	for e in extra {
		contact.position.push(e.position);
		contact.normal.push(e.normal);
		contact.area.push(e.area);
	}
	BodyShape {
		vertices: v,
		indices,
		faces,
		volume,
		com: mass.com,
		inertia: mass.inertia * grow.powi(5),
		radius,
		mean_radius,
		contact,
		capsules: Vec::new(),
	}
}

/// Convex hull of points: its vertices and outward triangles (swash `Engine.convex`).
fn convex(points: &[DVec3]) -> Option<(Vec<DVec3>, Vec<[u32; 3]>)> {
	let input: Vec<Vector> = points.iter().map(|p| Vector::new(p.x as f32, p.y as f32, p.z as f32)).collect();
	let (vertices, indices) = rapier3d::parry::transformation::try_convex_hull(&input).ok()?;
	let vertices = vertices.iter().map(|p| DVec3::new(p.x as f64, p.y as f64, p.z as f64)).collect();
	Some((vertices, indices))
}

/// Convex hull of arbitrary points, scaled, thinned to what the solver can afford (swash `Engine.hull`).
pub fn hull(points: &[DVec3], scale: f64) -> Option<BodyShape> {
	let scaled: Vec<DVec3> = points.iter().map(|p| *p * scale).collect();
	let (full_vertices, full_indices) = convex(&scaled)?;
	let few = thin(&full_vertices, MAX_VERTICES);
	if few.len() == full_vertices.len() {
		return Some(hull_shape(&full_vertices, &full_indices, 1.0));
	}
	let (lean_vertices, lean_indices) = convex(&few)?;
	let a = mass_of(&full_vertices, &full_indices).volume.abs();
	let b = mass_of(&lean_vertices, &lean_indices).volume.abs();
	// Half the lost volume is given back by growing the hull, so corners do not stick out of the visible stone.
	Some(hull_shape(&lean_vertices, &lean_indices, 0.5 + 0.5 * (a / b).cbrt()))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn cube() -> Vec<DVec3> {
		let mut points = Vec::new();
		for x in [-0.5, 0.5] {
			for y in [-0.5, 0.5] {
				for z in [-0.5, 0.5] {
					points.push(DVec3::new(x, y, z) + DVec3::new(2.0, 1.0, -3.0));
				}
			}
		}
		points
	}

	#[test]
	fn unit_cube_mass_properties() {
		let shape = hull(&cube(), 1.0).unwrap();
		assert!((shape.volume - 1.0).abs() < 1e-5, "volume {}", shape.volume);
		assert!((shape.com - DVec3::new(2.0, 1.0, -3.0)).length() < 1e-5);
		// A solid unit cube: 1/6 about every axis through its centre.
		assert!((shape.inertia.x_axis.x - 1.0 / 6.0).abs() < 1e-5);
		assert!(shape.inertia.y_axis.x.abs() < 1e-6);
	}
}
