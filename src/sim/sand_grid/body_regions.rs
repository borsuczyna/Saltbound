//! Where the body maps have to be drawn anew in this step (`sand_body_map.comp`, the wide map over
//! the domain, and `sand_body_fine.comp`, the fine map around the visitor).
//!
//! What a body map holds at a texel is a pure function of the rock instances the GPU has (pose,
//! motion, fixed), the sweeps of this step and the undisturbed beach. Most rocks lie still for good:
//! tracing them through the distance atlas every step, at every texel they cover, was most of the
//! cost of both maps. Instead the maps keep what they hold, and only the area of a rock whose GPU
//! data changed (old place and new place), or that is drawn along its way (sweeps, this step and
//! the last), is drawn again. A reset, the rocks switched on or off, or a new rock list redraws the
//! whole map.

use ash::vk;
use glam::{Quat, Vec3};

use crate::sim::dispatch::{push_full, Dispatcher};
use crate::sim::params::SAND_MAX_SWEEPS;
use crate::world::rocks::RockInstance;

/// Area in world metres: min x, min z, max x, max z.
pub type WorldRect = [f32; 4];

/// Metres around a rock's bounding circle that are drawn with it (rounding of texel centres).
const MARGIN: f32 = 0.02;

/// Everything of a rock instance the body maps read on the GPU (rock_field.glsl,
/// sand_body_trace.glsl). Equal signatures draw equal texels.
#[derive(Clone, Copy, PartialEq)]
struct Signature {
	archetype: usize,
	center: Vec3,
	rotation: Quat,
	scale: f32,
	radius: f32,
	linear: Vec3,
	still_seconds: f32,
	fixed: bool,
}

impl Signature {
	fn of(rock: &RockInstance) -> Self {
		Self {
			archetype: rock.archetype,
			center: rock.center,
			rotation: rock.rotation,
			scale: rock.scale,
			radius: rock.radius,
			linear: rock.motion.linear,
			still_seconds: rock.motion.still_seconds,
			fixed: rock.motion.fixed,
		}
	}

	/// The square around the bounding circle, and around it at `back` metres back on its way.
	fn area(&self, back: Vec3) -> WorldRect {
		let reach = self.radius * 1.05 + MARGIN;
		let start = self.center - back;
		[
			self.center.x.min(start.x) - reach,
			self.center.z.min(start.z) - reach,
			self.center.x.max(start.x) + reach,
			self.center.z.max(start.z) + reach,
		]
	}
}

/// A rock as the maps hold it now.
#[derive(Clone, Copy)]
struct Drawn {
	signature: Signature,
	area: WorldRect,
	/// It was drawn along its way: that way has to be wiped in the next step.
	swept: bool,
}

/// What the body maps have to draw in this step.
#[derive(Clone, Default)]
pub struct BodyChanges {
	/// Everything (after a reset, rocks switched on or off).
	pub full: bool,
	/// Areas to draw again, in world metres.
	pub areas: Vec<WorldRect>,
}

pub struct BodyRegions {
	/// The rocks as last observed (all of them, by instance index).
	observed: Vec<Signature>,
	/// The rocks as the maps hold them.
	drawn: Vec<Drawn>,
	/// Rocks were switched on, as the maps hold them; None: nothing drawn yet.
	enabled: Option<bool>,
	changes: BodyChanges,
	/// The changes were drawn; false while a planned step was not recorded (the frame was dropped),
	/// whose changes the next step draws as well.
	drawn_all: bool,
}

impl Default for BodyRegions {
	fn default() -> Self {
		Self {
			observed: Vec::new(),
			drawn: Vec::new(),
			enabled: None,
			changes: BodyChanges { full: true, areas: Vec::new() },
			drawn_all: true,
		}
	}
}

impl BodyRegions {
	/// The maps are as good as empty: draw everything in the next step.
	pub fn reset(&mut self) {
		self.enabled = None;
	}

	/// Takes in the rocks the GPU will have in the next step (always the whole list).
	pub fn observe(&mut self, instances: &[RockInstance]) {
		self.observed.clear();
		self.observed.extend(instances.iter().map(Signature::of));
	}

	/// Works out what to draw in this step, after the sweeps were written. `enabled`: rocks are on
	/// in this frame (`G.rock.w`).
	pub fn plan(&mut self, sweeps: &[[f32; 4]; SAND_MAX_SWEEPS * 2], enabled: bool) -> &BodyChanges {
		let changes = &mut self.changes;
		if self.drawn_all {
			changes.areas.clear();
			changes.full = false;
		}
		self.drawn_all = false;
		changes.full |= self.enabled != Some(enabled);
		self.enabled = Some(enabled);

		let mut ways = vec![None; self.observed.len()];
		for sweep in sweeps.chunks_exact(2) {
			let [index, steps, _, _] = sweep[0];
			let index = index.round() as usize;
			if steps.round() >= 2.0 && index < ways.len() {
				ways[index] = Some(Vec3::new(sweep[1][0], sweep[1][1], sweep[1][2]));
			}
		}

		for (index, signature) in self.observed.iter().enumerate() {
			let way = ways[index];
			let area = signature.area(way.unwrap_or(Vec3::ZERO));
			let now = Drawn { signature: *signature, area, swept: way.is_some() };
			match self.drawn.get_mut(index) {
				Some(drawn) => {
					if drawn.signature != *signature || drawn.swept || now.swept {
						changes.areas.push(union(drawn.area, area));
					}
					*drawn = now;
				}
				None => {
					changes.areas.push(area);
					self.drawn.push(now);
				}
			}
		}
		// Rocks that left the list leave nothing behind.
		for gone in self.drawn.drain(self.observed.len()..) {
			changes.areas.push(gone.area);
		}
		if changes.full {
			changes.areas.clear();
		}
		&self.changes
	}

	/// What `plan` decided for this step.
	pub fn changes(&self) -> &BodyChanges {
		&self.changes
	}

	/// The changes of this step were recorded.
	pub fn recorded(&mut self) {
		self.drawn_all = true;
	}
}

fn union(a: WorldRect, b: WorldRect) -> WorldRect {
	[a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Texel rectangles of a map to draw: first x, first z, width, height (texels).
pub type TexelRect = [i32; 4];

/// Most rectangles dispatched one by one; more are drawn as their bounding box.
const MOST_RECTS: usize = 12;

/// The texels of a square map that `areas` reach. Texel `t` of the map has its centre at world
/// `corner + (t + 0.5) * texel`; the map holds texels `first .. first + size` (a map that wraps
/// around holds any `size` consecutive ones). Clipped to the map.
pub fn texel_rects(areas: &[WorldRect], texel: f32, corner: f32, first: [i32; 2], size: i32) -> Vec<TexelRect> {
	let index = |world: f32| (world - corner) / texel - 0.5;
	let mut rects: Vec<TexelRect> = areas
		.iter()
		.filter_map(|area| {
			let x0 = (index(area[0]).floor() as i32).max(first[0]);
			let z0 = (index(area[1]).floor() as i32).max(first[1]);
			let x1 = (index(area[2]).ceil() as i32 + 1).min(first[0] + size);
			let z1 = (index(area[3]).ceil() as i32 + 1).min(first[1] + size);
			(x1 > x0 && z1 > z0).then_some([x0, z0, x1 - x0, z1 - z0])
		})
		.collect();
	if rects.len() > MOST_RECTS {
		let x0 = rects.iter().map(|r| r[0]).min().unwrap_or(0);
		let z0 = rects.iter().map(|r| r[1]).min().unwrap_or(0);
		let x1 = rects.iter().map(|r| r[0] + r[2]).max().unwrap_or(0);
		let z1 = rects.iter().map(|r| r[1] + r[3]).max().unwrap_or(0);
		rects = vec![[x0, z0, x1 - x0, z1 - z0]];
	}
	rects
}

/// Dispatches `pipeline` (8 x 8 invocations a group) over every rectangle: p0 = first x, first z,
/// width, height (texels), p3 as given.
pub fn dispatch_rects(dispatcher: &Dispatcher, pipeline: vk::Pipeline, variant: usize, rects: &[TexelRect], p3: [f32; 4]) {
	for rect in rects {
		let constants = push_full([rect[0] as f32, rect[1] as f32, rect[2] as f32, rect[3] as f32], [0.0; 4], [0.0; 4], p3);
		let groups = [(rect[2] as u32).div_ceil(8), (rect[3] as u32).div_ceil(8), 1];
		dispatcher.compute_default(pipeline, variant, &constants, groups);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::world::rocks::RockMotion;

	fn rock(x: f32) -> RockInstance {
		RockInstance {
			archetype: 0,
			center: Vec3::new(x, 0.0, 0.0),
			rotation: Quat::IDENTITY,
			scale: 1.0,
			radius: 0.5,
			mass: 1.0,
			movable: true,
			colour_seed: 0.0,
			tint: 0.0,
			lichen: 0.0,
			footprint: [0.4, 0.4],
			yaw: 0.0,
			embed_depth: 0.0,
			wetness_tile: 0,
			motion: RockMotion::default(),
		}
	}

	const NO_SWEEPS: [[f32; 4]; SAND_MAX_SWEEPS * 2] = [[0.0; 4]; SAND_MAX_SWEEPS * 2];

	#[test]
	fn the_first_step_draws_everything_then_nothing_while_rocks_lie_still() {
		let mut regions = BodyRegions::default();
		regions.observe(&[rock(0.0), rock(3.0)]);
		assert!(regions.plan(&NO_SWEEPS, true).full);
		regions.recorded();
		regions.observe(&[rock(0.0), rock(3.0)]);
		let changes = regions.plan(&NO_SWEEPS, true);
		assert!(!changes.full && changes.areas.is_empty());
	}

	#[test]
	fn a_step_that_was_not_recorded_is_drawn_with_the_next() {
		let mut regions = BodyRegions::default();
		regions.observe(&[rock(0.0)]);
		regions.plan(&NO_SWEEPS, true);
		regions.recorded();
		regions.observe(&[rock(1.0)]);
		regions.plan(&NO_SWEEPS, true);
		regions.observe(&[rock(1.0)]);
		assert_eq!(regions.plan(&NO_SWEEPS, true).areas.len(), 1);
	}

	#[test]
	fn a_moved_rock_redraws_its_old_and_new_place() {
		let mut regions = BodyRegions::default();
		regions.observe(&[rock(0.0), rock(3.0)]);
		regions.plan(&NO_SWEEPS, true);
		regions.recorded();
		regions.observe(&[rock(1.0), rock(3.0)]);
		let changes = regions.plan(&NO_SWEEPS, true);
		assert_eq!(changes.areas.len(), 1);
		let area = changes.areas[0];
		assert!(area[0] < -0.5 && area[2] > 1.5);
	}

	#[test]
	fn a_sweep_is_wiped_in_the_next_step() {
		let mut regions = BodyRegions::default();
		regions.observe(&[rock(0.0)]);
		regions.plan(&NO_SWEEPS, true);
		regions.recorded();
		let mut sweeps = NO_SWEEPS;
		sweeps[0] = [0.0, 3.0, 0.0, 0.0];
		sweeps[1] = [2.0, 0.0, 0.0, 0.0];
		assert!(regions.plan(&sweeps, true).areas[0][0] < -2.0);
		regions.recorded();
		assert!(regions.plan(&NO_SWEEPS, true).areas[0][0] < -2.0);
		regions.recorded();
		assert!(regions.plan(&NO_SWEEPS, true).areas.is_empty());
	}

	#[test]
	fn switching_rocks_redraws_everything() {
		let mut regions = BodyRegions::default();
		regions.observe(&[rock(0.0)]);
		regions.plan(&NO_SWEEPS, true);
		regions.recorded();
		assert!(regions.plan(&NO_SWEEPS, false).full);
	}

	#[test]
	fn rects_are_clipped_to_the_map() {
		let rects = texel_rects(&[[-1.0, -1.0, 1.0, 1.0]], 0.5, 0.0, [0, 0], 8);
		assert_eq!(rects, vec![[0, 0, 3, 3]]);
		assert!(texel_rects(&[[10.0, 10.0, 11.0, 11.0]], 0.5, 0.0, [0, 0], 8).is_empty());
		// A map anchored at -2 m: texel 0 is centred at -1.75 m.
		assert_eq!(texel_rects(&[[-1.8, -1.8, -1.7, -1.7]], 0.5, -2.0, [0, 0], 8), vec![[0, 0, 2, 2]]);
	}
}
