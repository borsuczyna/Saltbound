//! Ground cover of the island: soil under the palm grove, and the litter on the ground (dead
//! palm leaflets, small leaves, whole dry fronds, twigs, branches, wood chips, coconuts and their
//! husks). See docs/ground_cover.md.
//!
//! - `ground_rules`, `ground_map`: the ground map baked by the island generator,
//! - `litter_kinds`: what lies on the ground, shared with the shaders (`shaders/litter`),
//! - `litter_mesh`, `mesh_builder`: the procedural meshes of the litter,
//! - `pick`, `litter_bodies`, `litter_shapes`, `taken`: litter picked up by the player becomes a light
//!   rigid body, and so does a stiff piece whose ground was dug away from under it: it falls into the
//!   hole,
//! - `branch_field`: the branches lying near the player are bodies like the movable rocks,
//! - `plant_pieces`, `plant_debris`: shrubs and grass tussocks that were dug out fall apart into a
//!   body per stem with its leaves, or per clump of blades.

pub mod branch_field;
pub mod ground_map;
pub mod ground_rules;
pub mod litter_bodies;
pub mod litter_kinds;
pub mod litter_mesh;
pub mod litter_shapes;
pub mod mesh_builder;
pub mod pick;
pub mod plant_debris;
pub mod plant_pieces;
#[cfg(test)]
mod soil_check;
pub mod taken;

use glam::{Vec2, Vec3};

use crate::config::GroundSettings;
use crate::world::flora::broken::BrokenPlant;
use crate::world::rocks::handling::{Hand, GRAB_REACH};
use crate::world::rocks::interaction::RockInteraction;
use branch_field::{BranchField, WAKE_REACH};
use litter_bodies::{LitterBodies, LoosePiece};
use litter_kinds::LitterKind;
use litter_shapes::LitterShapes;
use pick::{LitterPick, PickAnswer};
use plant_debris::PlantDebris;
use taken::TakenItems;

const HINT_SECONDS: f32 = 2.0;
/// Pieces drawn from the CPU list at most, the nearest to the eye; mirrors GROUND_DYNAMIC_ITEMS.
pub const DYNAMIC_ITEMS: usize = 768;
/// Picked and undermined pieces that lie frozen at most.
const PICKED_LOOSE: usize = 256;
/// Branches reported a little beyond the reach (the eye moved since) are still taken over (m).
const WAKE_SLACK: f32 = 2.0;

/// What the renderer needs of the ground cover for one frame.
pub struct GroundFrame {
	pub settings: GroundSettings,
	pub eye: Vec3,
	/// Point of the ground the reticle rests on, for the litter pick.
	pub aim: Option<Vec3>,
	pub reach: f32,
	/// Pieces drawn from the CPU: bodies and frozen pieces (`LoosePiece::packed`), nearest first.
	pub loose: Vec<[f32; 12]>,
	/// The table of taken items (`TakenItems::table`).
	pub taken: Vec<u32>,
}

pub struct GroundCover {
	pub settings: GroundSettings,
	taken: TakenItems,
	shapes: LitterShapes,
	/// Pieces the hands took and stiff pieces that fell into a hole.
	bodies: LitterBodies,
	/// Branches near the player.
	branches: BranchField,
	/// Pieces of shrubs and tussocks that fell apart.
	debris: PlantDebris,
	/// The latest answer of the GPU pick.
	pick: Option<LitterPick>,
	/// Stiff pieces whose ground was dug away, waiting to become bodies.
	undermined: Vec<LitterPick>,
	/// Branches near the player that are not bodies yet.
	woken: Vec<LitterPick>,
	/// Plants that fell apart, waiting to become pieces.
	broken: Vec<BrokenPlant>,
	/// What the hands just took, for the window title, and for how many more seconds.
	hint: Option<(String, f32)>,
}

impl GroundCover {
	pub fn new(settings: GroundSettings) -> Self {
		Self {
			settings,
			taken: TakenItems::default(),
			shapes: LitterShapes::new(),
			bodies: LitterBodies::new(PICKED_LOOSE, false),
			branches: BranchField::default(),
			debris: PlantDebris::new(),
			pick: None,
			undermined: Vec::new(),
			woken: Vec::new(),
			broken: Vec::new(),
			hint: None,
		}
	}

	/// A new island or rock field: the solver was emptied, and the ground is untouched again.
	pub fn reset(&mut self) {
		self.taken.clear();
		self.bodies.clear();
		self.branches.clear();
		self.debris.clear();
		self.pick = None;
		self.undermined.clear();
		self.woken.clear();
		self.broken.clear();
	}

	pub fn receive(&mut self, answer: PickAnswer) {
		self.pick = answer.item;
		self.undermined.extend(answer.fallen.iter().flatten());
		self.woken.extend(answer.woken.iter().flatten());
	}

	/// Shrubs and tussocks that fell apart on the GPU (`world::flora::broken`).
	pub fn receive_broken(&mut self, plants: &[BrokenPlant]) {
		self.broken.extend_from_slice(plants);
	}

	/// Takes the item of `pick` from the scatter and makes it a body where it lay: a branch joins the
	/// branch field, anything else the bodies of picked pieces. None when the table of taken items is
	/// full.
	fn lift(&mut self, rocks: &mut RockInteraction, pick: &LitterPick, resting: bool) -> Option<usize> {
		if !self.taken.insert(pick.key) {
			return None;
		}
		let engine = &mut rocks.bodies.engine;
		let slot = if pick.kind == LitterKind::Branch {
			self.branches.wake(engine, &mut self.shapes, pick, resting)
		} else {
			self.bodies.spawn(engine, &mut self.shapes, &LoosePiece::from_pick(pick), self.settings.max_bodies)
		};
		if slot.is_none() {
			self.taken.remove(pick.key);
		}
		slot
	}

	/// The stiff pieces whose ground was dug away become bodies where they lay, and fall. The GPU
	/// keeps reporting a piece until the taken table reaches it, so each key is dropped once.
	fn drop_undermined(&mut self, rocks: &mut RockInteraction) {
		for piece in std::mem::take(&mut self.undermined) {
			if self.settings.litter_density <= 0.0 || self.taken.contains(piece.key) {
				continue;
			}
			self.lift(rocks, &piece, false);
		}
	}

	/// The branches near the player become resting bodies, the nearest first.
	fn wake_branches(&mut self, rocks: &mut RockInteraction, eye: Vec3) {
		let mut woken = std::mem::take(&mut self.woken);
		let distance = |pick: &LitterPick| Vec2::new(pick.position.x - eye.x, pick.position.z - eye.z).length();
		woken.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
		for pick in woken {
			if !self.branches.has_room() {
				break;
			}
			if self.settings.litter_density <= 0.0 || self.taken.contains(pick.key) || distance(&pick) > WAKE_REACH + WAKE_SLACK {
				continue;
			}
			self.lift(rocks, &pick, true);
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
		let Some(slot) = self.lift(rocks, &pick, false) else { return false };
		rocks.script_take(slot, hand);
		self.pick = None;
		let mass = self.shapes.mass(pick.kind, pick.variant, pick.scale);
		self.hint = Some((format!("Picked up a {} ({mass:.2} kg)", pick.kind.info().name), HINT_SECONDS));
		true
	}

	/// After the physics step. `eye` decides which branches are bodies.
	pub fn update(&mut self, rocks: &mut RockInteraction, eye: Vec3, dt: f32) {
		self.drop_undermined(rocks);
		self.wake_branches(rocks, eye);
		let engine = &mut rocks.bodies.engine;
		for plant in std::mem::take(&mut self.broken) {
			self.debris.break_apart(engine, &mut self.shapes, &plant);
		}
		let bodies_scope = crate::profile!("litter_bodies");
		self.bodies.update(engine, dt);
		self.debris.update(engine, dt);
		drop(bodies_scope);
		self.branches.update(engine, &mut self.shapes, eye, &mut self.taken);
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
		let engine = &rocks.bodies.engine;
		let mut pieces = Vec::new();
		self.bodies.pieces(engine, &mut pieces);
		self.debris.pieces(engine, &mut pieces);
		self.branches.pieces(&mut pieces);
		if pieces.len() > DYNAMIC_ITEMS {
			let distance = |piece: &LoosePiece| piece.position.distance_squared(eye);
			pieces.select_nth_unstable_by(DYNAMIC_ITEMS, |a, b| distance(a).total_cmp(&distance(b)));
			pieces.truncate(DYNAMIC_ITEMS);
		}
		GroundFrame {
			settings: self.settings,
			eye,
			aim,
			reach: GRAB_REACH,
			loose: pieces.iter().map(LoosePiece::packed).collect(),
			taken: self.taken.table().to_vec(),
		}
	}
}
