//! What a piece of litter is in the solver: its shape and its mass. Sticks and branches are made of
//! capsules along their wood (`physics::capsule_shape`) and weigh what their wood weighs; everything
//! else is the convex hull of its mesh (thin blades thickened), built once per mesh at scale 1 and
//! only rescaled for each body.

use glam::DVec3;

use super::litter_kinds::{first_mesh, mass_of, LitterKind};
use super::litter_mesh::LitterMeshes;
use crate::physics::capsule_shape::{capsule_shape, Segment};
use crate::physics::hull::{hull, BodyShape};

/// Lightest body the solver is given, kg: a single leaflet would be lighter.
pub const LIGHTEST: f32 = 0.03;

pub struct LitterShapes {
	pub meshes: LitterMeshes,
	/// Vertices of the convex hull of each mesh at scale 1, as the solver gets it (thinned).
	hulls: Vec<Option<Vec<DVec3>>>,
}

impl LitterShapes {
	pub fn new() -> Self {
		let meshes = LitterMeshes::build();
		let hulls = vec![None; meshes.meshes.len()];
		Self { meshes, hulls }
	}

	fn index(kind: LitterKind, variant: u32) -> usize {
		first_mesh(kind) + variant.min(kind.info().variants - 1) as usize
	}

	/// Mass of a piece at `scale`, kg, never below LIGHTEST.
	pub fn mass(&self, kind: LitterKind, variant: u32, scale: f32) -> f32 {
		let mesh = &self.meshes.meshes[Self::index(kind, variant)];
		let mass = match mesh.mass {
			Some(mass) => mass * scale.powi(3),
			None => mass_of(kind, scale),
		};
		mass.max(LIGHTEST)
	}

	/// The body of a piece at `scale`; its centre of mass in mesh coordinates is `shape.com`.
	pub fn shape(&mut self, kind: LitterKind, variant: u32, scale: f32) -> Option<BodyShape> {
		let index = Self::index(kind, variant);
		let scale = scale as f64;
		let mesh = &self.meshes.meshes[index];
		if !mesh.skeleton.is_empty() {
			let segments: Vec<Segment> = mesh
				.skeleton
				.iter()
				.map(|segment| Segment { from: segment.from * scale, to: segment.to * scale, radius: segment.radius * scale })
				.collect();
			return capsule_shape(&segments);
		}
		if self.hulls[index].is_none() {
			let unit = hull(&self.meshes.collision_points(kind, variant), 1.0)?;
			self.hulls[index] = Some(unit.vertices.iter().map(|vertex| *vertex + unit.com).collect());
		}
		hull(self.hulls[index].as_ref()?, scale)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn branches_are_capsules_and_leaves_hulls() {
		let mut shapes = LitterShapes::new();
		let branch = shapes.shape(LitterKind::Branch, 2, 1.2).expect("a branch");
		assert!(!branch.capsules.is_empty());
		let coconut = shapes.shape(LitterKind::Coconut, 0, 1.0).expect("a coconut");
		assert!(coconut.capsules.is_empty() && coconut.volume > 0.003);
		// The cached hull is only rescaled.
		let again = shapes.shape(LitterKind::Coconut, 0, 2.0).unwrap();
		assert!((again.volume / coconut.volume - 8.0).abs() < 0.05);
		// A branch weighs what its wood weighs, a leaflet at least the lightest body.
		let mass = shapes.mass(LitterKind::Branch, 2, 1.2);
		assert!((mass / (branch.volume as f32 * 600.0) - 1.0).abs() < 0.1, "{mass} kg");
		assert_eq!(shapes.mass(LitterKind::Leaflet, 0, 0.8), LIGHTEST);
		for variant in [0, 20, 58] {
			let sprig = shapes.shape(LitterKind::Sprig, variant, 1.0).expect("a sprig");
			assert!(sprig.volume > 0.0);
		}
	}
}
