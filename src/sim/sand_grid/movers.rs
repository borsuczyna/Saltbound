// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/BodyMaps.ts (update: movers, sweeps, boulders)
//
//! What the bodies mean for the sand in this step, from the rock instances the renderer receives
//! (always the whole list, so an index is the instance the GPU reads):
//! - movers (`uSimParams.movers` / `motions`): bodies that move, stopped less than AFTERMATH seconds
//!   ago or just came into the fine body map. Their tiles stay awake, and sand pushed out below
//!   them leaves on the side they move away from.
//! - sweeps (`uSimParams.sweeps`): fast bodies are drawn at several places along their way since the
//!   last step, so that a thrown stone prints at every bounce and a dragged one leaves a continuous
//!   furrow.
//! - boulders (`uSimParams.boulders`): small bodies lying still near the visitor, around which the
//!   wash scours trails in the fine relief.

use glam::{Vec2, Vec3};

use crate::sim::params::{SimParams, SAND_MAX_BOULDERS, SAND_MAX_MOVERS, SAND_MAX_SWEEPS};
use crate::sim::sand_relief::ReliefBodies;
use crate::world::rocks::RockInstance;

/// Seconds a body still counts as moving after it stopped (sand_body_trace.glsl BODY_AFTERMATH).
const AFTERMATH: f32 = 0.8;
/// Slower than this (m/s) a rock lies still.
const STILL_SPEED: f32 = 0.02;
/// Largest body (0.8 x its reach, m) that leaves a trail; larger ones the wash runs around on the
/// main grid already.
const LARGEST_TRAIL: f32 = 0.45;

#[derive(Clone, Copy)]
struct Track {
	center: Vec3,
	radius: f32,
	velocity: Vec2,
	fixed: bool,
	/// Seconds since it was last seen moving.
	still: f32,
	/// Seconds since it came into the fine body map.
	known: f32,
	/// It lay in the fine body map in the last step.
	near: bool,
	/// Way of its centre since the last step (m).
	way: Vec3,
}

#[derive(Default)]
pub struct Movers {
	tracks: Vec<Track>,
}

impl Movers {
	pub fn clear(&mut self) {
		self.tracks.clear();
	}

	/// Takes in the poses of all rocks.
	pub fn observe(&mut self, instances: &[RockInstance]) {
		self.tracks.truncate(instances.len());
		for (index, rock) in instances.iter().enumerate() {
			let motion = &rock.motion;
			let moving = motion.linear.length() > STILL_SPEED || motion.still_seconds > 0.0;
			let still = if motion.fixed {
				10.0
			} else if moving {
				motion.still_seconds.max(0.0)
			} else {
				10.0
			};
			let velocity = Vec2::new(motion.linear.x, motion.linear.z);
			match self.tracks.get_mut(index) {
				Some(track) => {
					track.way += rock.center - track.center;
					track.center = rock.center;
					track.radius = rock.radius;
					track.velocity = velocity;
					track.fixed = motion.fixed;
					track.still = track.still.min(still);
				}
				None => self.tracks.push(Track {
					center: rock.center,
					radius: rock.radius,
					velocity,
					fixed: motion.fixed,
					still,
					known: 10.0,
					near: false,
					way: Vec3::ZERO,
				}),
			}
		}
	}

	/// Ages the bodies by `dt` and writes movers, sweeps and boulders into the parameters. The fine
	/// body map covers `mapped` metres around `centre`. `fresh`: treat every body in it as just put
	/// down. Returns the number of movers and what the bodies mean for the relief.
	pub fn plan(&mut self, dt: f32, centre: Vec2, mapped: f32, fresh: bool, params: &mut SimParams) -> (usize, ReliefBodies) {
		let half = 0.5 * mapped;
		let mut movers = 0;
		let mut sweeps = 0;
		let mut bodies = ReliefBodies::default();
		params.sweeps = [[0.0; 4]; SAND_MAX_SWEEPS * 2];
		for (index, track) in self.tracks.iter_mut().enumerate() {
			let reach = track.radius;
			let off = (track.center.x - centre.x).abs().max((track.center.z - centre.y).abs()) - reach;
			let inside = off < half;
			track.known = if inside && (!track.near || fresh) { 0.0 } else { track.known + dt };
			track.near = inside;
			bodies.near |= inside;
			let moving = !track.fixed && track.still < AFTERMATH;
			if (moving || track.known < AFTERMATH) && movers < SAND_MAX_MOVERS {
				let c = track.center;
				params.movers[movers] = [c.x, c.y, c.z, reach];
				params.motions[movers] = [track.velocity.x, track.velocity.y, 0.0, 0.0];
				movers += 1;
			}
			if moving {
				// Fast bodies are drawn at several places along their way.
				let way = track.way.length();
				let steps = if way > 2.0 { 1 } else { ((way / (0.3 * reach)).ceil() as usize).clamp(1, 6) };
				if steps > 1 && sweeps < SAND_MAX_SWEEPS {
					params.sweeps[2 * sweeps] = [index as f32, steps as f32, 0.0, 0.0];
					params.sweeps[2 * sweeps + 1] = [track.way.x, track.way.y, track.way.z, 0.0];
					sweeps += 1;
				}
			} else {
				let wide = 0.8 * reach;
				if off < mapped && wide < LARGEST_TRAIL && bodies.boulders < SAND_MAX_BOULDERS {
					let c = track.center;
					params.boulders[bodies.boulders] = [c.x, c.y, c.z, wide];
					bodies.boulders += 1;
				}
			}
			track.way = Vec3::ZERO;
			track.still += dt;
		}
		(movers, bodies)
	}
}
