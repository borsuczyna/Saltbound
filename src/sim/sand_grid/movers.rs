// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/BodyMaps.ts (the movers)
//
//! Bodies the sand settles around (`uSimParams.movers` / `motions`): rocks that move or have
//! moved in the last AFTERMATH seconds. Their tiles stay awake, and sand pushed out below them
//! leaves on the side they move away from. Built from the rock instances the renderer receives.

use std::collections::HashMap;

use glam::{Vec2, Vec3};

use crate::sim::params::{SimParams, SAND_MAX_MOVERS};
use crate::world::rocks::RockInstance;

/// Seconds a body still counts as moving after it stopped (sand_body_map.comp AFTERMATH).
const AFTERMATH: f32 = 0.8;
/// Slower than this (m/s) a rock lies still.
const STILL_SPEED: f32 = 0.02;

#[derive(Clone, Copy)]
struct Mover {
	center: Vec3,
	radius: f32,
	velocity: Vec2,
	/// Seconds since it was last seen moving.
	age: f32,
}

#[derive(Default)]
pub struct Movers {
	movers: HashMap<usize, Mover>,
}

/// A rock moves when it is not a fixed boulder and either has speed or stopped only just now.
fn rock_is_moving(rock: &RockInstance) -> bool {
	let motion = &rock.motion;
	!motion.fixed
		&& (motion.linear.length() > STILL_SPEED || (motion.still_seconds > 0.0 && motion.still_seconds < AFTERMATH))
}

impl Movers {
	pub fn clear(&mut self) {
		self.movers.clear();
	}

	/// Takes in new poses of rocks (all of them, or the ones that moved).
	pub fn observe(&mut self, instances: &[RockInstance]) {
		for (index, rock) in instances.iter().enumerate() {
			if rock_is_moving(rock) {
				let velocity = Vec2::new(rock.motion.linear.x, rock.motion.linear.z);
				let age = rock.motion.still_seconds.max(0.0);
				self.movers.insert(index, Mover { center: rock.center, radius: rock.radius, velocity, age });
			} else {
				self.movers.remove(&index);
			}
		}
	}

	/// Ages the movers by `dt` and writes the ones still settling into the parameters; returns
	/// how many.
	pub fn plan(&mut self, dt: f32, params: &mut SimParams) -> usize {
		self.movers.retain(|_, mover| {
			mover.age += dt;
			mover.age < AFTERMATH
		});
		let mut count = 0;
		for mover in self.movers.values().take(SAND_MAX_MOVERS) {
			params.movers[count] = [mover.center.x, mover.center.y, mover.center.z, mover.radius];
			params.motions[count] = [mover.velocity.x, mover.velocity.y, 0.0, 0.0];
			count += 1;
		}
		count
	}
}
