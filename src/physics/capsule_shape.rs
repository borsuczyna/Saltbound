//! Bodies made of capsules: sticks and branches. Rapier collides them as a compound of capsules
//! along the wood, so a forked branch is not a blob; the sand contact, the water forces and the
//! inertia see a closed mesh of prisms around the same segments (`hull::hull_shape` works on any
//! closed mesh), whose cross-section has the area of the round wood, so it floats as deep.

use glam::DVec3;

use super::hull::{hull_shape, mass_of, BodyShape, CapsulePart};

/// Sides of the prism around a segment: its corners are the contact points with the sand.
const SIDES: usize = 5;

/// One straight piece of wood: its axis and radius, metres.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
	pub from: DVec3,
	pub to: DVec3,
	pub radius: f64,
}

impl Segment {
	pub fn length(&self) -> f64 {
		self.from.distance(self.to)
	}

	/// Volume of the round wood (the cylinder), m^3.
	pub fn volume(&self) -> f64 {
		std::f64::consts::PI * self.radius * self.radius * self.length()
	}
}

/// Circumradius of a prism of SIDES sides with the cross-section of a circle of `radius`.
fn prism_radius(radius: f64) -> f64 {
	let polygon = 0.5 * SIDES as f64 * (std::f64::consts::TAU / SIDES as f64).sin();
	radius * (std::f64::consts::PI / polygon).sqrt()
}

/// The closed prism around a segment, appended with outward triangles.
fn add_prism(segment: &Segment, vertices: &mut Vec<DVec3>, triangles: &mut Vec<[u32; 3]>) {
	let axis = (segment.to - segment.from).normalize();
	let side = axis.any_orthonormal_vector();
	let up = axis.cross(side);
	let radius = prism_radius(segment.radius);
	let first = vertices.len() as u32;
	for end in [segment.from, segment.to] {
		for corner in 0..SIDES {
			let angle = std::f64::consts::TAU * corner as f64 / SIDES as f64;
			vertices.push(end + (side * angle.cos() + up * angle.sin()) * radius);
		}
	}
	let mut prism: Vec<[u32; 3]> = Vec::with_capacity(4 * SIDES);
	let n = SIDES as u32;
	for corner in 0..n {
		let next = (corner + 1) % n;
		let (a, b, c, d) = (first + corner, first + next, first + n + corner, first + n + next);
		prism.push([a, b, d]);
		prism.push([a, d, c]);
	}
	for corner in 1..n - 1 {
		prism.push([first, first + corner + 1, first + corner]);
		prism.push([first + n, first + n + corner, first + n + corner + 1]);
	}
	// Whatever the handedness of the frame, every prism ends up wound outwards.
	let local: Vec<DVec3> = vertices[first as usize..].to_vec();
	let shifted: Vec<[u32; 3]> = prism.iter().map(|t| t.map(|i| i - first)).collect();
	if mass_of(&local, &shifted).volume < 0.0 {
		for triangle in &mut prism {
			triangle.swap(1, 2);
		}
	}
	triangles.extend(prism);
}

/// The body of a stick made of `segments` (metres, any frame). None when there is no wood.
pub fn capsule_shape(segments: &[Segment]) -> Option<BodyShape> {
	let wood: Vec<&Segment> = segments.iter().filter(|segment| segment.length() > 1.0e-4 && segment.radius > 0.0).collect();
	if wood.is_empty() {
		return None;
	}
	let mut vertices = Vec::with_capacity(wood.len() * 2 * SIDES);
	let mut triangles = Vec::with_capacity(wood.len() * 4 * SIDES);
	for segment in &wood {
		add_prism(segment, &mut vertices, &mut triangles);
	}
	let mut shape = hull_shape(&vertices, &triangles, 1.0);
	let com = shape.com;
	shape.capsules =
		wood.iter().map(|segment| CapsulePart { from: segment.from - com, to: segment.to - com, radius: segment.radius }).collect();
	Some(shape)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_stick_weighs_what_its_wood_weighs() {
		let stick = Segment { from: DVec3::new(1.0, 0.03, 2.0), to: DVec3::new(2.0, 0.03, 2.0), radius: 0.03 };
		let shape = capsule_shape(&[stick]).expect("a stick");
		let wood = stick.volume();
		assert!((shape.volume - wood).abs() < 0.01 * wood, "volume {} against {wood}", shape.volume);
		assert!((shape.com - DVec3::new(1.5, 0.03, 2.0)).length() < 1.0e-6);
		assert_eq!(shape.capsules.len(), 1);
		assert!((shape.capsules[0].from - DVec3::new(-0.5, 0.0, 0.0)).length() < 1.0e-6);
		// Long and thin: it turns easily about its axis, hardly end over end.
		assert!(shape.inertia.x_axis.x < 0.01 * shape.inertia.y_axis.y);
	}

	#[test]
	fn a_forked_branch_is_two_capsules() {
		let main = Segment { from: DVec3::ZERO, to: DVec3::new(1.0, 0.0, 0.0), radius: 0.02 };
		let shoot = Segment { from: DVec3::new(0.5, 0.0, 0.0), to: DVec3::new(0.8, 0.0, 0.3), radius: 0.01 };
		let shape = capsule_shape(&[main, shoot, Segment { from: DVec3::ONE, to: DVec3::ONE, radius: 0.01 }]).unwrap();
		assert_eq!(shape.capsules.len(), 2);
		assert!(shape.volume > main.volume());
		assert_eq!(shape.vertices.len(), 4 * SIDES);
		assert!(shape.contact.count() >= shape.vertices.len());
	}
}
