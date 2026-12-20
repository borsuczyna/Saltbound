// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/Tools.ts
//
//! Queue of hand tools, foot prints, heaps and lumps, handed to the GPU once per step
//! (`uSimParams.tools`, see `shaders/sim/sand_grid/sand_shapes.glsl`). Every operation acts on the
//! main grid and, where it lies in the window, on the fine relief (`relief_refine.comp`) alike.
//! Digging and pouring are volume-exact with a soft brush: the spade takes a volume, poured sand
//! lays one down, both smoothly with no step or rim, and the volume moved is booked into the
//! counters exactly as stored. Heaps and
//! lumps carry a volume too: what the ground gains or loses is exactly what they were given.

use std::collections::VecDeque;

use glam::Vec2;

use crate::sim::params::{SimParams, SAND_MAX_OPS};
use crate::sim::tools::{deposit_profile_integral, ToolCommand, ToolMode};

/// Kinds of operation (`SAND_*` in sand_shapes.glsl).
const KIND_DIG: f32 = 0.0;
const KIND_POUR: f32 = 1.0;
const KIND_GROOVE: f32 = 4.0;
const KIND_FOOT: f32 = 5.0;
const KIND_MOUND: f32 = 6.0;
const KIND_LUMP: f32 = 8.0;

/// The spade takes `depth rate x DIG_AREA r^2` (swash law.ts DIG_AREA); the game hands the depth
/// of this frame as the tool amount.
const DIG_AREA: f32 = 1.5;
/// Depth (m) of the furrow the push tool draws along its way.
const GROOVE_DEPTH: f32 = 0.05;
/// Radius of influence in units of the tool radius, or of the foot length (swash Tools.ts REACH).
/// The furrow's banks spread over three radii beside it (SAND_SHOULDER in sand_shapes.glsl).
const GROOVE_REACH: f32 = 4.0;
const FOOT_REACH: f32 = 0.68;
/// Reach of the soft brush of the spade and the pour in tool radii (sandSoft): it runs out smoothly
/// a third beyond the tool, so neither leaves a step or a rim.
const SOFT_REACH: f32 = 1.3;

/// Volume of sandsim_mound with radius 1, height 1 and no stretch, see sand_shapes.glsl.
const MOUND_K: f32 = 1.5;
const MOUND_UNIT: f32 =
	(std::f32::consts::PI / 3.0) * (1.0 + MOUND_K / 4.0) * (1.0 + (0.12 * 0.12 + 0.07 * 0.07) / 2.0);

/// One print of a foot (swash SandStamp, kinds foot-left and foot-right).
#[derive(Clone, Copy, Debug)]
pub struct FootStamp {
	pub at: Vec2,
	/// Direction the toes point, radians from +x towards +z.
	pub angle: f32,
	/// Length of the foot (m).
	pub size: f32,
	/// How deep the heel and the ball press in (m).
	pub depth: f32,
	pub left: bool,
}

/// Heap of sand where a ball came apart, or with a negative volume the hollow sand was taken from
/// (swash SandMound).
#[derive(Clone, Copy, Debug)]
pub struct SandMound {
	pub at: Vec2,
	/// m, before the stretch.
	pub radius: f32,
	/// m³; exactly what the ground gains or loses.
	pub volume: f32,
	/// Direction the heap is drawn out along, need not be normalised.
	pub heading: Vec2,
	/// Extra length along the heading, 0.5 = half again as long.
	pub stretch: f32,
	/// Moisture of the heap, 0..1; without it the ground keeps its own.
	pub moisture: Option<f32>,
	pub seed: f32,
}

/// A firm lump of damp sand set onto the beach, as a ball of sand pressed into place: half an
/// ellipsoid that stands on its own, with the packing of its sand. Walls and towers are lumps set on
/// lumps (swash SandLump).
#[derive(Clone, Copy, Debug)]
pub struct SandLump {
	pub at: Vec2,
	/// m, at the base.
	pub radius: f32,
	/// m³; exactly what the ground gains. Its height is 1.5 V / (π r²). Negative: the same shape is
	/// cut out.
	pub volume: f32,
	/// 0..1: 0 the grown beach, 0.4 patted, 0.6 a ball pressed by hand, 1 stamped.
	pub packing: f32,
	pub moisture: Option<f32>,
	pub heading: Vec2,
	/// Extra length along the heading; the volume stays.
	pub stretch: f32,
	/// How high the curve of its top is (m); without it the height the volume gives on flat ground.
	pub rounding: Option<f32>,
}

/// Where a stroke of one tool ended in the last frame: the next piece starts there.
#[derive(Clone, Copy)]
struct Stroke {
	mode: ToolMode,
	end: Vec2,
	seed: f32,
	frame: u32,
}

/// Twelve numbers of one operation: three vec4 of `uSimParams.tools`.
type Op = [f32; 12];

fn unit_or_x(heading: Vec2) -> Vec2 {
	let n = heading.length();
	if n > 1e-6 {
		heading / n
	} else {
		Vec2::X
	}
}

#[derive(Default)]
pub struct SandTools {
	queue: VecDeque<Op>,
	last: Option<Stroke>,
	frame: u32,
	/// Operations written into the parameters this step.
	pub count: usize,
}

impl SandTools {
	pub fn clear(&mut self) {
		self.queue.clear();
		self.last = None;
	}

	/// The player's tool of this frame: dig, pour or push. Grabbing is the sand in hand
	/// (`src/sim/sand/clump.rs`).
	pub fn brush(&mut self, tool: &ToolCommand) {
		let kind = match tool.mode {
			ToolMode::Dig => KIND_DIG,
			ToolMode::Deposit => KIND_POUR,
			ToolMode::Push => KIND_GROOVE,
			ToolMode::None | ToolMode::Grab => return,
		};
		if !(tool.radius > 0.0) || !(tool.center + Vec2::splat(tool.amount)).is_finite() {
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

		// The spade takes a volume and poured sand is a volume as well, both laid out with the soft
		// brush; the slide of the sand widens a deep hole and spreads a high heap.
		let (amount, reach) = match tool.mode {
			ToolMode::Dig => (tool.amount * DIG_AREA * radius * radius, SOFT_REACH * radius),
			ToolMode::Deposit => (tool.amount * deposit_profile_integral(radius), SOFT_REACH * radius),
			_ => (GROOVE_DEPTH, GROOVE_REACH * radius),
		};
		let first = if follows.is_some() { 0.0 } else { 1.0 };
		let c = tool.center;
		self.queue.push_back([start.x, start.y, c.x, c.y, radius, amount, kind, reach, first, seed, 0.0, 0.0]);
	}

	/// A foot came down on the sand.
	pub fn stamp(&mut self, s: &FootStamp) {
		if !(s.size > 0.0) || !(s.at.x + s.at.y + s.angle + s.depth).is_finite() {
			return;
		}
		let mirror = if s.left { -1.0 } else { 1.0 };
		let (sin, cos) = s.angle.sin_cos();
		self.queue.push_back([s.at.x, s.at.y, cos, sin, s.size, s.depth, KIND_FOOT, FOOT_REACH * s.size, 1.0, 0.0, mirror, 0.0]);
	}

	/// A heap laid down, or with a negative volume a hollow taken out.
	pub fn mound(&mut self, m: &SandMound) {
		if !(m.radius > 0.0) || !(m.at.x + m.at.y + m.volume).is_finite() {
			return;
		}
		let stretch = m.stretch.max(0.0);
		let heading = unit_or_x(m.heading);
		let height = m.volume / (MOUND_UNIT * m.radius * m.radius * (1.0 + stretch));
		let reach = 1.2 * m.radius * (1.0 + stretch);
		let moisture = m.moisture.unwrap_or(-1.0);
		self.queue.push_back([
			m.at.x, m.at.y, heading.x, heading.y, m.radius, height, KIND_MOUND, reach, 1.0, m.seed, moisture, stretch,
		]);
	}

	/// A firm lump set onto the beach (or cut out of it, with a negative volume).
	pub fn lump(&mut self, l: &SandLump) {
		if !(l.radius > 0.0) || l.volume == 0.0 || !(l.at.x + l.at.y + l.volume + l.packing).is_finite() {
			return;
		}
		let stretch = l.stretch.max(0.0);
		let heading = unit_or_x(l.heading);
		let height = 1.5 * l.volume / (std::f32::consts::PI * l.radius * l.radius * (1.0 + stretch));
		let reach = 1.05 * l.radius * (1.0 + stretch);
		let packing = l.packing.clamp(0.0, 1.0);
		let rounding = l.rounding.unwrap_or(height.abs());
		let moisture = l.moisture.unwrap_or(-1.0);
		self.queue.push_back([
			l.at.x,
			l.at.y,
			heading.x,
			heading.y,
			l.radius,
			height,
			KIND_LUMP,
			reach,
			1.0 + packing,
			rounding,
			moisture,
			stretch,
		]);
	}

	/// Writes what fits into this step into the parameters; the rest waits for the next one.
	pub fn flush(&mut self, params: &mut SimParams) {
		self.frame = self.frame.wrapping_add(1);
		let count = self.queue.len().min(SAND_MAX_OPS);
		for (k, op) in self.queue.drain(..count).enumerate() {
			params.tools[3 * k] = [op[0], op[1], op[2], op[3]];
			params.tools[3 * k + 1] = [op[4], op[5], op[6], op[7]];
			params.tools[3 * k + 2] = [op[8], op[9], op[10], op[11]];
		}
		self.count = count;
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn queue_hands_over_at_most_max_ops() {
		let mut tools = SandTools::default();
		let mut params: Box<SimParams> = Box::new(bytemuck::Zeroable::zeroed());
		for k in 0..20 {
			let mound = SandMound {
				at: Vec2::new(k as f32, 0.0),
				radius: 0.1,
				volume: -1e-3,
				heading: Vec2::X,
				stretch: 0.0,
				moisture: None,
				seed: 0.0,
			};
			tools.mound(&mound);
		}
		tools.flush(&mut params);
		assert_eq!(tools.count, SAND_MAX_OPS);
		tools.flush(&mut params);
		assert_eq!(tools.count, 4);
		assert_eq!(params.tools[0][0], 16.0);
	}

	#[test]
	fn mound_height_carries_its_volume() {
		let mut tools = SandTools::default();
		let mut params: Box<SimParams> = Box::new(bytemuck::Zeroable::zeroed());
		let mound = SandMound { at: Vec2::ZERO, radius: 0.2, volume: 2e-3, heading: Vec2::ZERO, stretch: 0.5, moisture: None, seed: 0.0 };
		tools.mound(&mound);
		tools.flush(&mut params);
		let height = params.tools[1][1];
		let volume = height * MOUND_UNIT * 0.2 * 0.2 * 1.5;
		assert!((volume - 2e-3).abs() < 1e-7);
	}
}
