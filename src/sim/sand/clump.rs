//! Held sand: cutting a round piece out of the beach (main grid and fine relief), holding it as a
//! ball of grains attracted towards the hold point, and releasing it. The grains are particles of the shared
//! particle system from the cut on (state HELD, tagged with the clump), so a release is only a
//! state flip and the released sand keeps the look of the ball while the particle system moves it.
//!
//! The press / release edges of the grab tool are tracked here; everything else lives on the
//! GPU (`shaders/common/sand_clump.glsl` describes the record, the tag and the density grid).
//! Before the particle system (`record`):
//! - press frame: `sand_clump_cut.comp` CAPTURE (copies the ground surface into the clump layer)
//!   then CARVE (lowers the detail heights, sums the removed volume, writes the clump record and
//!   reserves the particle slots), then `sand_clump_grains.comp` EMIT (HELD particles filling the
//!   cut volume);
//! - every held frame: `sand_clump_carry.comp` HOLD (ball centre spring to the reticle), then
//!   `sand_clump_grains.comp` HOLD (grains pulled towards their homes in the ball);
//! - release frame: `sand_clump_grains.comp` RELEASE (HELD -> FLYING), `sand_clump_carry.comp`
//!   RELEASE (clump HELD -> TRACKING).
//!
//! After the particle system (`record_fields`), for every slot with a held or landing clump:
//! `sand_clump_field.comp` CLEAR, BOUNDS, `sand_clump_carry.comp` FIT (grid fitted to the grains,
//! slot freed when none is left in the mass), `sand_clump_field.comp` SPLAT, RESOLVE (density grid
//! whose iso-surface is drawn as one merged sand surface) and HIDE (grains inside that surface are
//! not drawn as particles). Rendering: `src/renderer/clump_draw.rs`.

use ash::vk;

use super::particle_buffers::GATHER_ARGS_OFFSET;
use super::resources::{CLUMP_FIELD_SLOTS, CLUMP_FIELD_VOXELS, CLUMP_MAX_GRAINS, CLUMP_SURFACE_SIZE};
use super::SandFrame;
use crate::sim::dispatch::{push, push_wide, Push};
use crate::sim::tools::ToolMode;
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

/// Height of the bottom of the ball above the sand while carried (m).
const HOLD_HEIGHT: f32 = 0.12;
/// Workgroup size of the per-grain and per-voxel passes.
const GROUP_SIZE: u32 = 256;
const CUT_GROUP_SIZE: u32 = 16;
/// Seconds after a release during which the field passes of the slot are recorded. The GPU frees
/// the slot as soon as no grain is flying or sliding (`sand_clump_carry.comp` MAX_TRACKING_TIME
/// is the hard limit), the passes then exit at once.
const TRACKING_WINDOW: f32 = 21.0;

const CUT_MODE_CAPTURE: f32 = 0.0;
const CUT_MODE_CARVE: f32 = 1.0;
const CARRY_MODE_HOLD: f32 = 0.0;
const CARRY_MODE_RELEASE: f32 = 1.0;
const CARRY_MODE_FIT: f32 = 2.0;
const GRAINS_MODE_EMIT: f32 = 0.0;
const GRAINS_MODE_HOLD: f32 = 1.0;
const GRAINS_MODE_RELEASE: f32 = 2.0;
const FIELD_MODE_CLEAR: f32 = 0.0;
const FIELD_MODE_BOUNDS: f32 = 1.0;
const FIELD_MODE_SPLAT: f32 = 2.0;
const FIELD_MODE_RESOLVE: f32 = 3.0;
const FIELD_MODE_HIDE: f32 = 4.0;

struct Pipelines {
	cut: vk::Pipeline,
	carry: vk::Pipeline,
	grains: vk::Pipeline,
	field: vk::Pipeline,
}

/// CPU view of a field slot: whether its passes still need recording.
#[derive(Clone, Copy, Default)]
struct SlotActivity {
	held: bool,
	/// Seconds of tracking left after the release.
	tracking_left: f32,
}

impl SlotActivity {
	fn active(&self) -> bool {
		self.held || self.tracking_left > 0.0
	}
}

pub struct ClumpSystem {
	pipelines: Pipelines,
	/// The grab button was down last frame (one press = one clump).
	grabbing: bool,
	/// Slot of the clump held by the player, if the press cut one.
	held_slot: Option<usize>,
	slots: [SlotActivity; CLUMP_FIELD_SLOTS],
}

impl ClumpSystem {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			pipelines: Pipelines {
				cut: make("sand_clump_cut.comp"),
				carry: make("sand_clump_carry.comp"),
				grains: make("sand_clump_grains.comp"),
				field: make("sand_clump_field.comp"),
			},
			grabbing: false,
			held_slot: None,
			slots: [SlotActivity::default(); CLUMP_FIELD_SLOTS],
		}
	}

	/// Forgets the button and slot state (the GPU clump buffer is cleared with the sand resources).
	pub fn reset(&mut self) {
		self.grabbing = false;
		self.held_slot = None;
		self.slots = [SlotActivity::default(); CLUMP_FIELD_SLOTS];
	}

	/// Cut, hold and release. Recorded before the particle system (the cut emits particles).
	pub fn record(&mut self, frame: &SandFrame) {
		let tool = frame.tool;
		let grabbing = tool.mode == ToolMode::Grab;
		let pressed = grabbing && !self.grabbing;
		let released = !grabbing && self.grabbing;
		self.grabbing = grabbing;

		let aim_on_sand = tool.amount > 0.5;
		if pressed && aim_on_sand {
			let slot = self.free_slot();
			self.record_cut(frame, slot);
			self.record_grains(frame, GRAINS_MODE_EMIT, slot);
			self.held_slot = Some(slot);
			self.slots[slot] = SlotActivity { held: true, tracking_left: 0.0 };
		}

		let Some(slot) = self.held_slot else {
			return;
		};
		if grabbing {
			self.record_carry(frame, CARRY_MODE_HOLD, slot);
			self.record_grains(frame, GRAINS_MODE_HOLD, slot);
		}
		if released {
			// Grains first: they only flip while their clump is still HELD.
			self.record_grains(frame, GRAINS_MODE_RELEASE, slot);
			self.record_carry(frame, CARRY_MODE_RELEASE, slot);
			self.held_slot = None;
			self.slots[slot] = SlotActivity { held: false, tracking_left: TRACKING_WINDOW };
		}
	}

	/// Density grids of the held and landing clumps. Recorded after the particle system, so the
	/// grids follow the grains' positions of this frame.
	pub fn record_fields(&mut self, frame: &SandFrame) {
		for slot in 0..CLUMP_FIELD_SLOTS {
			if !self.slots[slot].active() {
				continue;
			}

			let voxel_groups = [CLUMP_FIELD_VOXELS.div_ceil(GROUP_SIZE), 1, 1];
			self.record_field_direct(frame, FIELD_MODE_CLEAR, slot, voxel_groups);
			self.record_field_indirect(frame, FIELD_MODE_BOUNDS, slot);
			self.record_carry(frame, CARRY_MODE_FIT, slot);
			self.record_field_indirect(frame, FIELD_MODE_SPLAT, slot);
			self.record_field_direct(frame, FIELD_MODE_RESOLVE, slot, voxel_groups);
			self.record_field_indirect(frame, FIELD_MODE_HIDE, slot);

			let activity = &mut self.slots[slot];
			activity.tracking_left = (activity.tracking_left - frame.frame_dt).max(0.0);
		}
	}

	/// Slot for a new cut: an idle one, else the one whose sand has been landing the longest.
	fn free_slot(&self) -> usize {
		(0..CLUMP_FIELD_SLOTS)
			.filter(|&slot| !self.slots[slot].held)
			.min_by(|&a, &b| self.slots[a].tracking_left.total_cmp(&self.slots[b].tracking_left))
			.unwrap_or(0)
	}

	fn record_cut(&self, frame: &SandFrame, slot: usize) {
		let tool = frame.tool;
		let cut = |mode: f32, groups: [u32; 3]| {
			let constants = push(
				[tool.aim_point.x, tool.aim_point.z, tool.radius, mode],
				[tool.aim_yaw, slot as f32, slot as f32, 0.0],
			);
			frame.dispatcher.compute_default(self.pipelines.cut, frame.variant, &constants, groups);
		};
		let capture_groups = CLUMP_SURFACE_SIZE.div_ceil(CUT_GROUP_SIZE);
		cut(CUT_MODE_CAPTURE, [capture_groups, capture_groups, 1]);
		cut(CUT_MODE_CARVE, [1, 1, 1]);
	}

	fn record_carry(&self, frame: &SandFrame, mode: f32, slot: usize) {
		let tool = frame.tool;
		let aim_on_sand = if tool.amount > 0.5 { 1.0 } else { 0.0 };
		let constants = push_wide(
			[tool.aim_point.x, tool.aim_point.y, tool.aim_point.z, mode],
			[frame.frame_dt, aim_on_sand, HOLD_HEIGHT, slot as f32],
			[0.0; 4],
		);
		frame.dispatcher.compute_default(self.pipelines.carry, frame.variant, &constants, [1, 1, 1]);
	}

	fn record_grains(&self, frame: &SandFrame, mode: f32, slot: usize) {
		let constants = push([mode, frame.frame_dt, slot as f32, 0.0], [0.0; 4]);
		if mode == GRAINS_MODE_EMIT {
			let groups = [CLUMP_MAX_GRAINS.div_ceil(GROUP_SIZE), 1, 1];
			frame.dispatcher.compute_default(self.pipelines.grains, frame.variant, &constants, groups);
		} else {
			self.dispatch_over_particles(frame, self.pipelines.grains, &constants);
		}
	}

	fn record_field_direct(&self, frame: &SandFrame, mode: f32, slot: usize, groups: [u32; 3]) {
		let constants = push([mode, slot as f32, 0.0, 0.0], [0.0; 4]);
		frame.dispatcher.compute_default(self.pipelines.field, frame.variant, &constants, groups);
	}

	fn record_field_indirect(&self, frame: &SandFrame, mode: f32, slot: usize) {
		let constants = push([mode, slot as f32, 0.0, 0.0], [0.0; 4]);
		self.dispatch_over_particles(frame, self.pipelines.field, &constants);
	}

	/// Dispatch over the alive particles, sized by the particle system's last finalize pass.
	fn dispatch_over_particles(&self, frame: &SandFrame, pipeline: vk::Pipeline, constants: &Push) {
		let dispatcher = frame.dispatcher;
		let context = dispatcher.context;
		dispatcher.bind(vk::PipelineBindPoint::COMPUTE, pipeline, frame.variant, constants);
		unsafe {
			context.device.cmd_dispatch_indirect(
				dispatcher.command_buffer,
				frame.resources.particle_control.buffer,
				GATHER_ARGS_OFFSET,
			);
		}
		memory_barrier(context, dispatcher.command_buffer);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		let pipelines = &self.pipelines;
		for pipeline in [pipelines.cut, pipelines.carry, pipelines.grains, pipelines.field] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
