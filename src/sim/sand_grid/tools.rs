// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/Tools.ts
//
//! The player's sand tools as operations of the main sand grid (`uSimParams.tools`, see
//! `shaders/sim/sand_grid/sand_shapes.glsl`). Digging and pouring are volume-exact: the spade takes
//! a volume down to a bowl, poured sand fills up to a heap, and the volume moved is booked into the
//! counters exactly as stored. Inside the sand detail window the detail stamps edit the sand
//! instead; these operations only act outside it.

use glam::Vec2;

use crate::sim::params::{SimParams, SAND_MAX_OPS};
use crate::sim::tools::{deposit_profile_integral, ToolCommand, ToolMode};

/// Kinds of operation (`SAND_*` in sand_shapes.glsl).
const KIND_DIG: f32 = 0.0;
const KIND_POUR: f32 = 1.0;
const KIND_GROOVE: f32 = 4.0;

/// The spade takes `depth rate x DIG_AREA r^2` (swash law.ts DIG_AREA); the game hands the depth
/// of this frame as the tool amount.
const DIG_AREA: f32 = 1.5;
/// Depth (m) of the furrow the push tool draws along its way.
const GROOVE_DEPTH: f32 = 0.05;
/// Reach of a furrow in tool radii (swash Tools.ts REACH.groove).
const GROOVE_REACH: f32 = 2.5;

/// Where a stroke of one tool ended in the last frame: the next piece starts there.
#[derive(Clone, Copy)]
struct Stroke {
	mode: ToolMode,
	end: Vec2,
	seed: f32,
	frame: u32,
}

#[derive(Default)]
pub struct SandTools {
	last: Option<Stroke>,
	frame: u32,
	/// Operations written into the parameters this frame.
	pub count: usize,
}

impl SandTools {
	pub fn clear(&mut self) {
		self.last = None;
	}

	/// Writes this frame's operation (at most one: the player has one tool) into the parameters.
	/// `outside_detail`: the detail window does not take the tool, the main grid must.
	pub fn plan(&mut self, tool: &ToolCommand, outside_detail: bool, params: &mut SimParams) {
		self.frame = self.frame.wrapping_add(1);
		self.count = 0;
		let kind = match tool.mode {
			ToolMode::Dig => KIND_DIG,
			ToolMode::Deposit => KIND_POUR,
			ToolMode::Push => KIND_GROOVE,
			ToolMode::None | ToolMode::Grab => return,
		};
		if !outside_detail || !(tool.radius > 0.0) || !(tool.center + Vec2::splat(tool.amount)).is_finite() {
			return;
		}
		let radius = tool.radius;
		// A stroke goes on when the same tool was used in the last frame close to where it is now.
		let slack = 0.02 + 0.5 * radius;
		let follows = self.last.filter(|last| {
			last.mode == tool.mode && self.frame.wrapping_sub(last.frame) <= 1 && last.end.distance(tool.center) < slack
		});
		let seed = match follows {
			Some(last) => last.seed,
			None => {
				let noise = (tool.center.x * 12.9898 + tool.center.y * 78.233 + self.frame as f32).sin() * 43758.5453;
				noise.abs().fract() * std::f32::consts::TAU
			}
		};
		// Start exactly where the last piece ended, so rounding leaves no gaps. A new furrow starts a
		// little behind the tool along its direction, so that it presses at once.
		let start = match follows {
			Some(last) => last.end,
			None if tool.mode == ToolMode::Push => tool.center - tool.direction.normalize_or_zero() * 0.02,
			None => tool.center,
		};
		self.last = Some(Stroke { mode: tool.mode, end: tool.center, seed, frame: self.frame });

		let (amount, reach) = match tool.mode {
			ToolMode::Dig => (tool.amount * DIG_AREA * radius * radius, 1.2 * radius + 0.65),
			ToolMode::Deposit => (tool.amount * deposit_profile_integral(radius), 1.2 * radius + 0.8),
			_ => (GROOVE_DEPTH, GROOVE_REACH * radius),
		};
		let first = if follows.is_some() { 0.0 } else { 1.0 };
		params.tools[0] = [start.x, start.y, tool.center.x, tool.center.y];
		params.tools[1] = [radius, amount, kind, reach];
		params.tools[2] = [first, seed, 0.0, 0.0];
		self.count = 1;
		debug_assert!(self.count <= SAND_MAX_OPS);
	}
}
