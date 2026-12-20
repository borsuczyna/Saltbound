//! What the rocks ask of the sand each frame, consumed by the sand detail editing
//! (`src/sim/sand/detail_editing.rs`, kinds 5 and 6 of `sand_detail_stamp.comp`).
//!
//! - `RockSite`: every rock with its resting state; resting rocks get a contact moat, fillet and
//!   rim stamped once per detail window placement.
//! - `RockImprint`: sand displaced by a rock body this frame (impact crater, furrow of a sliding
//!   or rolling rock, settling into loose sand, the hole left by a lifted rock).
//!
//! Since the swash port the bodies never edit sand: `RockInteraction::take_frame` always hands
//! over an empty frame, and prints, furrows and packing come from the sim's body maps, which read
//! the rock instances (pose and `RockMotion`). The types stay only until the sim port removes
//! their consumers.

use glam::{Vec2, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct RockSite {
	pub instance: usize,
	pub center: Vec3,
	pub radius: f32,
	/// Lying still on the sand (not held, flying, rolling or sliding).
	pub at_rest: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct RockImprint {
	pub instance: usize,
	/// Centre and radius of the rock at its pose this frame.
	pub center: Vec3,
	pub radius: f32,
	/// The body is pressed this much deeper than its pose (m).
	pub sink: f32,
	/// Horizontal direction of motion (zero when vertical).
	pub direction: Vec2,
	/// 0 = rim all around, 1 = berm ploughed ahead of the motion.
	pub plough: f32,
	/// Share of the displaced sand thrown up as particles, and their speed (m/s).
	pub ejected_fraction: f32,
	pub eject_speed: f32,
}

/// Rock state handed to the sand system for one frame.
#[derive(Clone, Debug, Default)]
pub struct RockSandFrame {
	pub sites: Vec<RockSite>,
	pub imprints: Vec<RockImprint>,
}
