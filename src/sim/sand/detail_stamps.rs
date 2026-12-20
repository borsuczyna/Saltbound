//! Stamps applied to the sand detail window (`shaders/sim/sand_detail_stamp.comp`): tool brushes,
//! footprints and rock contacts (resting contact and the imprint of a moving rock body). A stamp knows its shape parameters and its bounding box in
//! global detail texels; the pass recording lives in `detail_editing.rs`.

use glam::{IVec2, Vec2};

use super::window::DetailWindow;
use crate::sim::dispatch::Push;
use crate::sim::tools::{deposit_profile_integral, ToolCommand, ToolMode};
use crate::world::rocks::sand_contact::{RockImprint, RockSite};

/// Window sim cells next to the edge that stay with the coarse tool (fade band + one cell).
const WINDOW_EDGE_CELLS: f32 = 3.0;
/// Deposits land on a dome this many brush radii wide (DEPOSIT_SPREAD in sand_detail_shapes.glsl).
const DEPOSIT_SPREAD: f32 = 1.35;
/// Berm of the push brush reaches this many radii from the centre.
const PUSH_EXTENT_RADII: f32 = 1.55;
/// Foot length and the reach of its rim beyond the toes / heel (m).
pub const FOOT_LENGTH: f32 = 0.25;
const FOOT_RIM_REACH: f32 = 0.05;
/// Resting rock contact: moat depth and width grow with the rock (m); bowl and rim reach this many
/// moat widths beyond the rock (ROCK_RIM_CENTRE + 3 ROCK_RIM_SPREAD in sand_detail_rock_contact.glsl).
const ROCK_MOAT_DEPTH: (f32, f32, f32) = (0.012, 0.03, 0.05);
const ROCK_MOAT_WIDTH: (f32, f32, f32) = (0.06, 0.22, 0.32);
const ROCK_CONTACT_REACH_WIDTHS: f32 = 3.0;
/// Rock body imprint: the rim reaches this far beyond the rock (radius fraction + metres).
const ROCK_BODY_REACH: (f32, f32) = (0.6, 0.07);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StampKind {
	Dig = 1,
	Deposit = 2,
	Push = 3,
	Foot = 4,
	RockContact = 5,
	RockBody = 6,
}

impl StampKind {
	/// Stamps that move sand inside the window need the MEASURE pass before APPLY.
	pub fn needs_measure(self) -> bool {
		self != StampKind::Dig
	}

	/// Rock bodies first find how deep they reach into the detail surface (CONTACT pass).
	pub fn needs_contact(self) -> bool {
		self == StampKind::RockBody
	}
}

/// Passes of sand_detail_stamp.comp, in recording order CONTACT, MEASURE, APPLY.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StampPass {
	Measure = 0,
	Apply = 1,
	Contact = 2,
}

#[derive(Clone, Copy, Debug)]
pub struct Stamp {
	pub kind: StampKind,
	pub center: Vec2,
	/// Brush radius or foot length (m).
	pub size: f32,
	/// Depth (m), deposit volume (m^3) or foot depth scale, see the shader header.
	pub amount: f32,
	/// Push direction or heel -> toe direction (unit).
	pub direction: Vec2,
	/// Foot side: +1 right, -1 left.
	pub side: f32,
	/// Rock stamps: p3 of the shader (instance, moat width | ejected fraction, eject speed, plough).
	pub rock: [f32; 4],
	/// Half extent of the affected square (m).
	pub extent: f32,
}

impl Stamp {
	fn new(kind: StampKind, center: Vec2, size: f32, amount: f32, extent: f32) -> Self {
		Self { kind, center, size, amount, direction: Vec2::X, side: 1.0, rock: [0.0; 4], extent }
	}

	/// Detail stamp for a dig / deposit / push tool command, if the brush lies inside the window.
	pub fn from_tool(tool: &ToolCommand, window: &DetailWindow) -> Option<Self> {
		let stamp = match tool.mode {
			ToolMode::Dig => Self::new(StampKind::Dig, tool.center, tool.radius, tool.amount, tool.radius * 1.05),
			ToolMode::Deposit => {
				// The game converts its volume budget into the peak of the coarse deposit profile.
				let volume = tool.amount * deposit_profile_integral(tool.radius);
				Self::new(StampKind::Deposit, tool.center, tool.radius, volume, tool.radius * DEPOSIT_SPREAD)
			}
			ToolMode::Push => {
				let extent = tool.radius * PUSH_EXTENT_RADII;
				let mut stamp = Self::new(StampKind::Push, tool.center, tool.radius, tool.amount, extent);
				stamp.direction = tool.direction.try_normalize().unwrap_or(Vec2::X);
				stamp
			}
			ToolMode::None | ToolMode::Grab => return None,
		};
		window_interior_contains(window, stamp.center, stamp.extent).then_some(stamp)
	}

	pub fn foot(center: Vec2, direction: Vec2, side: f32, depth_scale: f32) -> Self {
		let mut stamp = Self::new(StampKind::Foot, center, FOOT_LENGTH, depth_scale, 0.5 * FOOT_LENGTH + FOOT_RIM_REACH);
		stamp.direction = direction;
		stamp.side = side;
		stamp
	}

	/// Moat, fillet and rim where a resting rock meets the sand (idempotent).
	pub fn rock_contact(site: &RockSite) -> Self {
		let scaled = |(base, per_metre, limit): (f32, f32, f32)| (base + per_metre * site.radius).min(limit);
		let depth = scaled(ROCK_MOAT_DEPTH);
		let width = scaled(ROCK_MOAT_WIDTH);
		let center = Vec2::new(site.center.x, site.center.z);
		let extent = site.radius + ROCK_CONTACT_REACH_WIDTHS * width;
		let mut stamp = Self::new(StampKind::RockContact, center, site.radius, depth, extent);
		stamp.rock = [site.instance as f32, width, 0.0, 0.0];
		stamp
	}

	/// Sand displaced by a rock body: crater, furrow, settling or the hole of a lifted rock.
	pub fn rock_body(imprint: &RockImprint) -> Self {
		let center = Vec2::new(imprint.center.x, imprint.center.z);
		let extent = imprint.radius * (1.0 + ROCK_BODY_REACH.0) + ROCK_BODY_REACH.1;
		let mut stamp = Self::new(StampKind::RockBody, center, imprint.radius, imprint.sink, extent);
		stamp.direction = imprint.direction;
		stamp.rock = [imprint.instance as f32, imprint.ejected_fraction, imprint.eject_speed, imprint.plough];
		stamp
	}

	/// First global detail texel (aligned to 8) and texel count of the affected box, clipped to
	/// the window. None when nothing of it is inside.
	pub fn texel_box(&self, window: &DetailWindow) -> Option<(IVec2, IVec2)> {
		let texel = window.texel_size();
		let half_domain = window.half_domain();
		let to_texel = |world: Vec2| (world + Vec2::splat(half_domain)) / texel;
		let window_first = window.origin_texel();
		let window_end = window_first + IVec2::splat(window.resolution as i32);

		let first = to_texel(self.center - Vec2::splat(self.extent)).floor().as_ivec2().max(window_first);
		let end = to_texel(self.center + Vec2::splat(self.extent)).ceil().as_ivec2().min(window_end);
		if end.x <= first.x || end.y <= first.y {
			return None;
		}
		let aligned_first = IVec2::new(first.x & !7, first.y & !7);
		Some((aligned_first, end - aligned_first))
	}

	/// Push constants of sand_detail_stamp.comp.
	pub fn push_constants(&self, first_texel: IVec2, pass: StampPass, slot: usize) -> Push {
		let pass = pass as u32 as f32;
		[
			self.center.x,
			self.center.y,
			self.size,
			self.kind as u32 as f32,
			self.amount,
			self.direction.x,
			self.direction.y,
			slot as f32,
			first_texel.x as f32,
			first_texel.y as f32,
			pass,
			self.side,
			self.rock[0],
			self.rock[1],
			self.rock[2],
			self.rock[3],
		]
	}
}

/// True when a square of half size `extent` around `center` lies inside the part of the detail
/// window that the detail grid owns (away from the fade band at its edge).
pub fn window_interior_contains(window: &DetailWindow, center: Vec2, extent: f32) -> bool {
	let texel = window.texel_size();
	let cell = texel * super::window::TEXELS_PER_CELL as f32;
	let first = window.origin_texel().as_vec2() * texel - Vec2::splat(window.half_domain());
	let size = window.resolution as f32 * texel;
	let margin = WINDOW_EDGE_CELLS * cell + extent;
	let low = first + Vec2::splat(margin);
	let high = first + Vec2::splat(size - margin);

	center.cmpge(low).all() && center.cmple(high).all()
}

/// Whether the detail grid takes this tool command (the coarse brush must then be skipped).
pub fn detail_handles_tool(tool: &ToolCommand, window: &DetailWindow) -> bool {
	Stamp::from_tool(tool, window).is_some()
}
