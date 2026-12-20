//! Static colliders of the palm trunks: a short chain of capsules along each trunk axis, so the
//! player walks round the curve of a leaning palm rather than through it.

use super::library::FloraLibrary;
use super::placement::{PlantInstance, TrunkCapsule};

/// Capsules per trunk; the shortest trunks get one.
const SEGMENTS: usize = 3;
/// Trunks shorter than this (young palms) are left to their fronds and get no collider.
const MIN_TRUNK: f32 = 0.5;

pub fn trunk_capsules(library: &FloraLibrary, plants: &[PlantInstance]) -> Vec<TrunkCapsule> {
	let mut capsules = Vec::new();
	for plant in plants {
		let Some(axis) = &library.models[plant.model as usize].trunk else { continue };
		let length = axis.length();
		if length * plant.scale < MIN_TRUNK {
			continue;
		}
		let segments = if length * plant.scale < 2.0 { 1 } else { SEGMENTS };
		let to_world = |point: glam::Vec3| plant.position + plant.rotation * (point * plant.scale);
		for segment in 0..segments {
			let s0 = length * segment as f32 / segments as f32;
			let s1 = length * (segment + 1) as f32 / segments as f32;
			let (from, _) = axis.at(s0);
			let (to, _) = axis.at(s1);
			// The radius of the middle of the segment: the flare at the foot stays visual.
			let (_, radius) = axis.at(0.5 * (s0 + s1).max(0.6));
			capsules.push(TrunkCapsule { from: to_world(from), to: to_world(to), radius: radius * plant.scale * 0.95 });
		}
	}
	capsules
}
