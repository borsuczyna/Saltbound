// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Physics.ts (throwOut), src/physics/Events.ts (Crater)
//
//! A heavy impact throws sand out of its crater (`physics::events::Crater`): it is taken out of the
//! ground in a ring around the print, more in front of the body than behind it, and flies on as
//! grains, which lay it down where they come down. Nothing is made or lost: the crater gets wider
//! than the stone and the sand lies in front of it, as after a boulder hit a beach.

use glam::{Vec2, Vec3};

use super::pour::SandPour;
use crate::sim::sand_grid::roots::RootMap;
use crate::sim::sand_grid::tools::SandMound;

/// Sand thrown out of a crater, as the physics reports it.
#[derive(Clone, Copy, Debug)]
pub struct SandCrater {
	pub at: Vec2,
	/// Mean radius of the body (m).
	pub radius: f32,
	/// m³ thrown out.
	pub volume: f32,
	pub moisture: f32,
	pub velocity: Vec3,
}

/// Directions around a crater.
const RING: usize = 6;
/// Volume of one grain of a crater's spray (m³): as the grains of a clump, coarser for a bucket of
/// sand, so that a big crater does not take the whole pool.
const GRAIN: f32 = 2.6e-7;
const MOST_GRAINS: f32 = 60_000.0;

/// The hollows the sand is taken from, and the sand set flying. `ground`: height of the sand at the
/// front of the ring.
pub fn throw_out(c: &SandCrater, ground: f32) -> ([SandMound; RING], SandPour) {
	let flat = Vec2::new(c.velocity.x, c.velocity.z);
	let forward = if flat.length() > 0.05 { flat.normalize() } else { Vec2::ZERO };
	let ring = 1.15 * c.radius;
	let directions: [Vec2; RING] = std::array::from_fn(|k| Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_3));
	let weights = directions.map(|d| 1.0 + 0.6 * d.dot(forward));
	let total: f32 = weights.iter().sum();
	let hollows = std::array::from_fn(|k| SandMound {
		at: c.at + directions[k] * ring,
		radius: 0.55 * c.radius,
		volume: -c.volume * weights[k] / total,
		heading: Vec2::X,
		stretch: 0.0,
		moisture: None,
		seed: 1.7 * k as f32,
	});
	let front = c.at + forward * ring;
	let grains = (c.volume / GRAIN).clamp(64.0, MOST_GRAINS) as u32;
	let thickness = c.volume / (std::f32::consts::PI * c.radius * c.radius);
	let launch = SandPour {
		centre: Vec3::new(front.x, ground + 0.1 + 0.5 * thickness, front.y),
		radius: c.radius,
		thickness,
		particle_count: grains,
		moisture: c.moisture,
		velocity: c.velocity,
		// Dry sand fans out wider than damp (swash SandFlight: ±0.5 rad, 45 % against ±0.25, 25 %).
		random_speed: c.velocity.length() * if c.moisture < 0.08 { 0.45 } else { 0.25 },
		// What lay there flies: soil in the grove, sand on the beach.
		soil: None,
	};
	(hollows, launch)
}

/// The crater as the roots of the trees leave it: its volume shrinks with the strongest hold over
/// the ring its hollows are taken from, and nothing is thrown out where they hold it all.
pub fn held_by_roots(c: &SandCrater, roots: &RootMap) -> Option<SandCrater> {
	let ring = 1.15 * c.radius;
	let around = (0..RING).map(|k| c.at + Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_3) * ring);
	let hold = around.fold(roots.hold_at(c.at), |most, point| most.max(roots.hold_at(point)));
	let volume = c.volume * (1.0 - hold);
	(volume > 1e-6).then_some(SandCrater { volume, ..*c })
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn what_is_taken_out_flies() {
		let crater = SandCrater { at: Vec2::ZERO, radius: 0.3, volume: 0.02, moisture: 0.1, velocity: Vec3::new(2.0, 3.0, 0.0) };
		let (hollows, launch) = throw_out(&crater, 0.0);
		let taken: f32 = hollows.iter().map(|m| -m.volume).sum();
		assert!((taken - 0.02).abs() < 1e-6);
		assert!((launch.volume() - 0.02).abs() < 1e-4);
		// More is taken in front of the body than behind it.
		assert!(hollows[0].volume < hollows[3].volume);
	}
}
