//! Which rocks changed between two uploads of the rock field.
//!
//! The physics uploads every instance every frame, but almost all rocks lie still almost all the
//! time. Comparing each upload with the previous one tells the GPU passes that only depend on the
//! rocks' placement (the solid map, the rock layer of the sun shadow map) whether they must run.

use glam::{Quat, Vec3};

use crate::world::rocks::RockInstance;

/// Seconds after its last motion that a rock still counts as moving in the solid map
/// (`AFTERMATH` in shaders/rocks/solid_map.comp, swash BodyMaps).
const SOLID_MAP_AFTERMATH: f32 = 0.8;

/// Bounding sphere of a rock, world space.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RockBounds {
	pub center: Vec3,
	pub radius: f32,
}

/// What changed with an upload.
#[derive(Default, Debug)]
pub struct PoseChanges {
	/// Rocks were added or removed: everything that shows them must be rebuilt.
	pub replaced: bool,
	/// The solid map differs: a rock moved, or started or stopped counting as moving.
	pub solids: bool,
	/// Where the rocks that moved were and are now (two spheres per moved rock).
	pub moved: Vec<RockBounds>,
}

/// Everything the solid map and the shadow layer read from one instance.
#[derive(Clone, Copy, PartialEq)]
struct Placement {
	archetype: usize,
	center: Vec3,
	rotation: Quat,
	scale: f32,
	radius: f32,
}

#[derive(Clone, Copy, PartialEq)]
struct SolidState {
	placement: Placement,
	moving: bool,
}

impl SolidState {
	fn new(instance: &RockInstance) -> Self {
		let motion = instance.motion;
		Self {
			placement: Placement {
				archetype: instance.archetype,
				center: instance.center,
				rotation: instance.rotation,
				scale: instance.scale,
				radius: instance.radius,
			},
			moving: !motion.fixed && motion.still_seconds < SOLID_MAP_AFTERMATH,
		}
	}

	fn bounds(&self) -> RockBounds {
		RockBounds { center: self.placement.center, radius: self.placement.radius }
	}
}

#[derive(Default)]
pub struct PoseTracker {
	previous: Option<Vec<SolidState>>,
}

impl PoseTracker {
	/// Compares `instances` with the previous upload and remembers them.
	pub fn observe(&mut self, instances: &[RockInstance]) -> PoseChanges {
		let current: Vec<SolidState> = instances.iter().map(SolidState::new).collect();
		let mut changes = PoseChanges::default();
		match &self.previous {
			Some(previous) if previous.len() == current.len() => {
				for (before, now) in previous.iter().zip(&current) {
					if before.placement != now.placement {
						changes.moved.push(before.bounds());
						changes.moved.push(now.bounds());
					}
					changes.solids |= before != now;
				}
			}
			_ => {
				changes.replaced = true;
				changes.solids = true;
			}
		}

		self.previous = Some(current);
		changes
	}

	/// The next upload counts as a new field.
	pub fn forget(&mut self) {
		self.previous = None;
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::world::rocks::RockMotion;

	fn rock(x: f32, still_seconds: f32) -> RockInstance {
		RockInstance {
			archetype: 1,
			center: Vec3::new(x, 0.0, 0.0),
			rotation: Quat::IDENTITY,
			scale: 0.5,
			radius: 0.6,
			mass: 10.0,
			movable: true,
			colour_seed: 0.0,
			tint: 0.0,
			lichen: 0.0,
			footprint: [0.4, 0.4],
			yaw: 0.0,
			embed_depth: 0.1,
			wetness_tile: 0,
			motion: RockMotion { still_seconds, ..RockMotion::default() },
		}
	}

	#[test]
	fn resting_rocks_change_nothing_and_moved_ones_report_both_places() {
		let mut tracker = PoseTracker::default();
		assert!(tracker.observe(&[rock(0.0, 5.0), rock(3.0, 5.0)]).replaced);

		let still = tracker.observe(&[rock(0.0, 5.1), rock(3.0, 5.1)]);
		assert!(!still.replaced && !still.solids && still.moved.is_empty());

		let moved = tracker.observe(&[rock(0.0, 5.2), rock(3.5, 0.0)]);
		assert!(moved.solids);
		assert_eq!(moved.moved, vec![RockBounds { center: Vec3::new(3.0, 0.0, 0.0), radius: 0.6 }, RockBounds { center: Vec3::new(3.5, 0.0, 0.0), radius: 0.6 }]);
	}

	#[test]
	fn coming_to_rest_rebuilds_the_solid_map_once() {
		let mut tracker = PoseTracker::default();
		tracker.observe(&[rock(0.0, 0.7)]);
		let settled = tracker.observe(&[rock(0.0, 0.85)]);
		assert!(settled.solids && settled.moved.is_empty());
		assert!(!tracker.observe(&[rock(0.0, 0.9)]).solids);
	}

	#[test]
	fn a_different_count_replaces_the_field() {
		let mut tracker = PoseTracker::default();
		tracker.observe(&[rock(0.0, 1.0)]);
		assert!(tracker.observe(&[rock(0.0, 1.0), rock(2.0, 1.0)]).replaced);
	}
}
