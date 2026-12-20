//! Ground cover of the island: soil under the palm grove, and the litter on the ground (dead
//! palm leaflets, small leaves, whole dry fronds, twigs, branches, wood chips, coconuts and their
//! husks). See docs/ground_cover.md.
//!
//! - `ground_rules`, `ground_map`: the ground map baked by the island generator,
//! - `litter_kinds`: what lies on the ground, shared with the shaders (`shaders/litter`),
//! - `litter_mesh`, `mesh_builder`: the procedural meshes of the litter,
//! - `pick`, `litter_bodies`, `taken`: litter picked up by the player becomes a light rigid body, and
//!   so does a stiff piece whose ground was dug away from under it: it falls into the hole.

pub mod ground_map;
pub mod ground_rules;
pub mod litter_bodies;
pub mod litter_kinds;
pub mod litter_mesh;
pub mod mesh_builder;
pub mod pick;
#[cfg(test)]
mod soil_check;
pub mod taken;

use glam::Vec3;

use crate::config::GroundSettings;
use crate::world::rocks::handling::{Hand, GRAB_REACH};
use crate::world::rocks::interaction::RockInteraction;
use litter_bodies::LitterBodies;
use pick::{LitterPick, PickAnswer};
use taken::TakenItems;

const HINT_SECONDS: f32 = 2.0;

/// What the renderer needs of the ground cover for one frame.
pub struct GroundFrame {
	pub settings: GroundSettings,
	pub eye: Vec3,
	/// Point of the ground the reticle rests on, for the litter pick.
	pub aim: Option<Vec3>,
	pub reach: f32,
	/// Pieces drawn from the CPU: bodies and frozen pieces (`LoosePiece::packed`).
	pub loose: Vec<[f32; 12]>,
	/// The table of taken items (`TakenItems::table`).
	pub taken: Vec<u32>,
}

pub struct GroundCover {
	pub settings: GroundSettings,
	taken: TakenItems,
	bodies: LitterBodies,
	/// The latest answer of the GPU pick.
	pick: Option<LitterPick>,
	/// Stiff pieces whose ground was dug away, waiting to become bodies.
	undermined: Vec<LitterPick>,
	/// What the hands just took, for the window title, and for how many more seconds.
	hint: Option<(String, f32)>,
}

impl GroundCover {
	pub fn new(settings: GroundSettings) -> Self {
		Self { settings, taken: TakenItems::default(), bodies: LitterBodies::new(), pick: None, undermined: Vec::new(), hint: None }
	}

	/// A new island or rock field: the solver was emptied, and the ground is untouched again.
	pub fn reset(&mut self) {
		self.taken.clear();
		self.bodies.clear();
		self.pick = None;
		self.undermined.clear();
	}

	pub fn receive(&mut self, answer: PickAnswer) {
		self.pick = answer.item;
		self.undermined.extend(answer.fallen.iter().flatten());
	}

	/// The stiff pieces whose ground was dug away become bodies where they lay, and fall. The GPU
	/// keeps reporting a piece until the taken table reaches it, so each key is dropped once.
	fn drop_undermined(&mut self, rocks: &mut RockInteraction) {
		for piece in std::mem::take(&mut self.undermined) {
			if self.settings.litter_density <= 0.0 || self.taken.contains(piece.key) || !self.taken.insert(piece.key) {
				continue;
			}
			self.bodies.spawn(&mut rocks.bodies.engine, &piece, self.settings.max_bodies);
		}
	}

	/// The grab key was pressed: takes the piece of litter under the reticle into the hands, unless a
	/// rock or a body lies nearer. True when it did.
	pub fn take(&mut self, rocks: &mut RockInteraction, hand: Hand) -> bool {
		let Some(pick) = self.pick else { return false };
		if self.settings.litter_density <= 0.0 || self.taken.contains(pick.key) || rocks.bodies.held().is_some() {
			return false;
		}
		let eye = hand.eye.as_dvec3();
		let ray = hand.forward.as_dvec3().normalize_or(glam::DVec3::NEG_Z);
		if let Some(hit) = rocks.bodies.pick_body(eye, ray, GRAB_REACH as f64) {
			if hit.distance < pick.distance as f64 {
				return false;
			}
		}
		if !self.taken.insert(pick.key) {
			return false;
		}
		let Some(slot) = self.bodies.spawn(&mut rocks.bodies.engine, &pick, self.settings.max_bodies) else {
			return false;
		};
		rocks.script_take(slot, hand);
		self.pick = None;
		let mass = litter_kinds::mass_of(pick.kind, pick.scale);
		self.hint = Some((format!("Picked up a {} ({mass:.2} kg)", pick.kind.info().name), HINT_SECONDS));
		true
	}

	/// After the physics step.
	pub fn update(&mut self, rocks: &mut RockInteraction, dt: f32) {
		self.drop_undermined(rocks);
		self.bodies.update(&rocks.bodies.engine, dt);
		if let Some((_, seconds)) = self.hint.as_mut() {
			*seconds -= dt;
			if *seconds <= 0.0 {
				self.hint = None;
			}
		}
	}

	/// Short message for the window title.
	pub fn hint(&self) -> Option<&str> {
		self.hint.as_ref().map(|(text, _)| text.as_str())
	}

	pub fn frame(&self, rocks: &RockInteraction, eye: Vec3, aim: Option<Vec3>) -> GroundFrame {
		GroundFrame {
			settings: self.settings,
			eye,
			aim,
			reach: GRAB_REACH,
			loose: self.bodies.pieces(&rocks.bodies.engine),
			taken: self.taken.table().to_vec(),
		}
	}
}
