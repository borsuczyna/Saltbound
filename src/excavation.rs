//! Scripted excavations for reproducible audio scenarios (`--tool trench`, `--tool pour`).
//!
//! The beach is flat (about 1:30) and any hole dug below sea level floods from the groundwater
//! within seconds (`seep` in sand_erosion.comp), so water only flows where the waves put it above
//! the water table. Both scenarios therefore work with the swash:
//!   trench: a shallow basin on the upper beach, kept ABOVE the water table, and a narrow (0.45 m)
//!           channel from it down through the swash zone into the sea. Every uprush runs up the
//!           channel and tops up the basin; the basin and the channel then drain back to the sea
//!           as a trickle. Once the sea calms (see `preset::scheduled_swell`) the trickle dies out.
//!   pour:   a deep pit in the upper swash zone. It floods from the groundwater to sea level, and
//!           every uprush pours over its steep rim into it.
//! The basin / pit is dug first, then the channel from the inland end towards the sea, so the
//! channel opens to the water last. Each step digs at one point until the CPU mirror of the sand
//! surface is below the step's floor (or a frame budget runs out).

use glam::{Vec2, Vec3};

use crate::sim::tools::{ToolCommand, ToolMode};
use crate::world::heightfield::HeightField;

/// The swell spin-up runs the water many times faster; dig only afterwards.
const FIRST_FRAME: u32 = 170;
/// Depth removed per second while digging (same as the player's shovel).
const DIG_SPEED: f32 = 1.6;
const CHANNEL_SPACING: f32 = 0.12;
const PIT_FRAME_BUDGET: u32 = 240;
const CHANNEL_FRAME_BUDGET: u32 = 40;
const SEARCH_LIMIT: f32 = 25.0;
/// Frames between a dig and the moment the CPU height mirror shows it (readback latency).
const READBACK_LATENCY: usize = 2;

struct DigStep {
	centre: Vec2,
	radius: f32,
	floor: f32,
	budget: u32,
}

/// Geometry of one scenario.
struct Layout {
	pit_inland: f32,
	pit_radius: f32,
	pit_floor: f32,
	channel_radius: f32,
	channel_floor_at_pit: f32,
	channel_floor_at_sea: f32,
	/// How far the channel continues into the water beyond the waterline.
	sea_overlap: f32,
}

impl Layout {
	fn has_channel(&self) -> bool {
		self.channel_radius > 0.0
	}
}

const TRENCH: Layout = Layout {
	pit_inland: 3.0,
	pit_radius: 0.7,
	pit_floor: 0.04,
	channel_radius: 0.22,
	channel_floor_at_pit: 0.03,
	channel_floor_at_sea: -0.06,
	sea_overlap: 1.0,
};

const POUR: Layout = Layout {
	pit_inland: 1.6,
	pit_radius: 0.75,
	pit_floor: -0.4,
	channel_radius: 0.0,
	channel_floor_at_pit: 0.0,
	channel_floor_at_sea: 0.0,
	sea_overlap: 0.0,
};

/// Where the camera should stand to watch (and listen to) the excavation.
pub struct Viewpoint {
	pub eye: Vec3,
	pub yaw: f32,
	pub pitch: f32,
}

pub struct ExcavationScript {
	steps: Vec<DigStep>,
	index: usize,
	frames_on_step: u32,
	/// Depth dug in the last frames, not yet visible in the read-back heights.
	in_flight: [f32; READBACK_LATENCY],
	viewpoint: Viewpoint,
}

impl ExcavationScript {
	/// Plans the scenario `kind` ("trench" or "pour") at the beach in front of the spawn point.
	pub fn plan(kind: &str, field: &HeightField, spawn: Vec2, seaward: Vec2) -> Option<Self> {
		let layout = match kind {
			"trench" => &TRENCH,
			"pour" => &POUR,
			_ => return None,
		};
		let seaward = seaward.normalize_or_zero();
		let waterline = Self::find_waterline(field, spawn, seaward)?;
		let pit = waterline - seaward * layout.pit_inland;

		let mut steps = vec![DigStep { centre: pit, radius: layout.pit_radius, floor: layout.pit_floor, budget: PIT_FRAME_BUDGET }];
		let channel_start = pit + seaward * (layout.pit_radius * 0.8);
		let channel_end = waterline + seaward * layout.sea_overlap;
		let length = (channel_end - channel_start).dot(seaward).max(0.0);
		let count = if layout.has_channel() { (length / CHANNEL_SPACING).ceil() as usize } else { 0 };
		for index in (0..=count).filter(|_| layout.has_channel()) {
			let fraction = index as f32 / count.max(1) as f32;
			steps.push(DigStep {
				centre: channel_start + seaward * (length * fraction),
				radius: layout.channel_radius,
				floor: layout.channel_floor_at_pit + (layout.channel_floor_at_sea - layout.channel_floor_at_pit) * fraction,
				budget: CHANNEL_FRAME_BUDGET,
			});
		}

		// Stand beside the excavation, slightly inland of its middle, looking at it.
		let side = Vec2::new(-seaward.y, seaward.x);
		let middle = if layout.has_channel() { (pit + waterline) * 0.5 } else { pit };
		let stand = middle + side * 2.2 - seaward * 0.6;
		let ground = field.height_at(stand).max(0.0);
		let eye = Vec3::new(stand.x, ground + 1.6, stand.y);
		let look = Vec3::new(middle.x, field.height_at(middle), middle.y) - eye;
		let viewpoint = Viewpoint {
			eye,
			yaw: (-look.x).atan2(-look.z),
			pitch: (look.y / Vec2::new(look.x, look.z).length().max(1.0e-3)).atan(),
		};

		Some(Self { steps, index: 0, frames_on_step: 0, in_flight: [0.0; READBACK_LATENCY], viewpoint })
	}

	/// First point along `seaward` from `start` whose sand lies below sea level.
	fn find_waterline(field: &HeightField, start: Vec2, seaward: Vec2) -> Option<Vec2> {
		let mut distance = 0.0;
		while distance < SEARCH_LIMIT {
			let point = start + seaward * distance;
			if field.height_at(point) < 0.0 {
				return Some(point);
			}
			distance += 0.1;
		}
		None
	}

	pub fn viewpoint(&self) -> &Viewpoint {
		&self.viewpoint
	}

	/// Tool command of this frame; `ToolCommand::NONE` before the start and once finished.
	pub fn next(&mut self, field: &HeightField, frame: u32, dt: f32) -> ToolCommand {
		if frame < FIRST_FRAME {
			return ToolCommand::NONE;
		}
		while let Some(step) = self.steps.get(self.index) {
			let pending: f32 = self.in_flight.iter().sum();
			let excess = field.height_at(step.centre) - step.floor - pending;
			if excess > 0.0 && self.frames_on_step < step.budget {
				let amount = (DIG_SPEED * dt.min(1.0 / 30.0)).min(excess + 0.005);
				self.frames_on_step += 1;
				self.in_flight.rotate_right(1);
				self.in_flight[0] = amount;
				return ToolCommand { mode: ToolMode::Dig, center: step.centre, radius: step.radius, amount, direction: Vec2::ZERO, ..ToolCommand::NONE };
			}
			self.index += 1;
			self.frames_on_step = 0;
		}
		self.in_flight.rotate_right(1);
		self.in_flight[0] = 0.0;
		ToolCommand::NONE
	}
}
