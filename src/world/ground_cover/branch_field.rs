//! Branches lying on the forest floor are real bodies near the player, like the movable rocks: the
//! GPU reports every branch of the scatter within `WAKE_REACH` of the eye (`litter_wake.comp`); each
//! is taken from the scatter and laid into the solver asleep exactly where it was drawn, with
//! capsules along its wood and the mass of its wood. It collides with the player's capsule (light
//! enough to be kicked aside), with rocks, other branches and palm trunks, rests on the sand, is
//! undermined when the sand under it is dug away, floats and drifts in the swash, and the hands take,
//! carry and throw it like a stone. Asleep it costs nothing but a probe now and then.
//!
//! Beyond `SLEEP_REACH` a branch at rest leaves the solver again: one that never moved goes back to
//! the scatter (its key leaves the taken table), one that moved stays where it lies as a loose piece
//! and gets its body back when the player returns.

use glam::{DVec3, Quat, Vec2, Vec3};

use super::litter_bodies::{body_of, LoosePiece};
use super::litter_shapes::LitterShapes;
use super::pick::LitterPick;
use super::taken::TakenItems;
use crate::physics::engine::{Engine, LightBody};
use crate::physics::rigid::LITTER_WOOD;

/// Branches within this distance of the eye become bodies (m); mirrors LITTER_WAKE_REACH.
pub const WAKE_REACH: f32 = 25.0;
/// Beyond this distance a branch at rest leaves the solver again (m).
const SLEEP_REACH: f32 = 32.0;
/// Branch bodies alive at most; nearer branches beyond them wait until the player moves on.
const MAX_BODIES: usize = 160;
/// A branch that lies within this distance (m) and turn (cosine of half the angle, about 2.5
/// degrees) of where the scatter laid it goes back to the scatter.
const UNMOVED_DISTANCE: f32 = 0.03;
const UNMOVED_TURN: f32 = 0.99975;

struct Body {
	slot: usize,
	/// Centre of mass relative to the mesh origin, in mesh axes.
	com: DVec3,
}

struct LyingBranch {
	/// Key of the item in the scatter (in the taken table while it lies here).
	key: u32,
	/// Where it lies now.
	piece: LoosePiece,
	/// Where the scatter laid it.
	scattered: (Vec3, Quat),
	body: Option<Body>,
}

impl LyingBranch {
	fn unmoved(&self) -> bool {
		let (position, rotation) = self.scattered;
		self.piece.position.distance(position) < UNMOVED_DISTANCE && self.piece.rotation.dot(rotation).abs() > UNMOVED_TURN
	}

	fn distance_to(&self, eye: Vec3) -> f32 {
		Vec2::new(self.piece.position.x - eye.x, self.piece.position.z - eye.z).length()
	}
}

#[derive(Default)]
pub struct BranchField {
	branches: Vec<LyingBranch>,
	/// Engine slots of retired branch bodies, for reuse.
	free: Vec<usize>,
	/// Branches with a body.
	alive: usize,
}

impl BranchField {
	/// The solver was emptied (a new rock field): every branch is back in the scatter.
	pub fn clear(&mut self) {
		self.branches.clear();
		self.free.clear();
		self.alive = 0;
	}

	/// Room for another branch body taken over from the scatter.
	pub fn has_room(&self) -> bool {
		self.alive < MAX_BODIES
	}

	/// The branch of the scatter `pick`, whose key the caller has just taken, becomes a body where
	/// it lies: asleep (`resting`, taken over near the player) or moving (its ground was dug away,
	/// or the hands take it). Returns its engine slot.
	pub fn wake(&mut self, engine: &mut Engine, shapes: &mut LitterShapes, pick: &LitterPick, resting: bool) -> Option<usize> {
		let piece = LoosePiece::from_pick(pick);
		let body = self.put(engine, shapes, &piece, resting)?;
		let slot = body.slot;
		self.branches.push(LyingBranch { key: pick.key, piece, scattered: (pick.position, pick.rotation), body: Some(body) });
		Some(slot)
	}

	fn put(&mut self, engine: &mut Engine, shapes: &mut LitterShapes, piece: &LoosePiece, resting: bool) -> Option<Body> {
		let (desc, com) = body_of(shapes, piece)?;
		let light = LightBody { material: &LITTER_WOOD, debris: false, resting };
		let slot = engine.put_light(self.free.pop(), desc, light);
		self.alive += 1;
		Some(Body { slot, com })
	}

	fn retire(&mut self, engine: &mut Engine, slot: usize) {
		engine.retire(slot);
		self.free.push(slot);
		self.alive -= 1;
	}

	/// After the physics step: where the bodies hold the branches now; far branches at rest leave the
	/// solver (back into the scatter when they never moved), near ones without a body get one.
	pub fn update(&mut self, engine: &mut Engine, shapes: &mut LitterShapes, eye: Vec3, taken: &mut TakenItems) {
		let _scope = crate::profile!("branch_field");
		let held = engine.carry.body;
		let mut index = 0;
		while index < self.branches.len() {
			let distance = self.branches[index].distance_to(eye);
			if let Some(body) = &self.branches[index].body {
				let slot = body.slot;
				let com = body.com;
				let b = &engine.bodies[slot];
				let (enabled, asleep) = (b.enabled, b.asleep);
				if enabled {
					self.branches[index].piece.follow(engine, slot, com);
				}
				if distance > SLEEP_REACH && (asleep || !enabled) && held != Some(slot) {
					self.retire(engine, slot);
					let branch = &mut self.branches[index];
					branch.body = None;
					if branch.unmoved() && taken.remove(branch.key) {
						self.branches.swap_remove(index);
						continue;
					}
				}
			} else if distance < WAKE_REACH && self.has_room() {
				let piece = self.branches[index].piece;
				self.branches[index].body = self.put(engine, shapes, &piece, true);
			}
			index += 1;
		}
	}

	/// Every branch the renderer draws from the CPU.
	pub fn pieces(&self, out: &mut Vec<LoosePiece>) {
		out.extend(self.branches.iter().map(|branch| branch.piece));
	}
}
