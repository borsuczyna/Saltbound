//! Held sand: cutting a round piece out of the detail window, holding it as a cloud of grains
//! attracted towards the hold point, and releasing the grains as particles.
//!
//! The press / release edges of the grab tool are tracked here; everything else lives on the
//! GPU (`shaders/common/sand_clump.glsl` describes the record and the grains):
//! - press frame: `sand_clump_cut.comp` CAPTURE (copies the ground surface into the clump layer)
//!   then CARVE (lowers the detail heights, sums the removed volume, writes the clump record),
//!   then `sand_clump_grains.comp` INIT (fills the cut volume with grains);
//! - every held frame: `sand_clump_carry.comp` HOLD (cloud centre spring to the reticle, density
//!   grid placement), `sand_clump_grains.comp` HOLD (grains pulled towards their homes around the
//!   centre), then `sand_clump_field.comp` CLEAR / SPLAT / RESOLVE (density grid whose
//!   iso-surface is drawn as one merged sand surface);
//! - release frame: `sand_clump_carry.comp` RELEASE (reserves particle slots), then
//!   `sand_clump_release.comp` (one particle per grain, exactly the cut volume in total), then
//!   `sand_clump_carry.comp` FINALISE (frees the slot).
//! Rendering: `src/renderer/clump_draw.rs`.

use ash::vk;

use super::resources::{CLUMP_FIELD_VOXELS, CLUMP_GRAIN_CAPACITY, CLUMP_SURFACE_SIZE};
use super::SandFrame;
use crate::sim::dispatch::{push, push_wide};
use crate::sim::tools::ToolMode;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

/// Clump slot and surface layer used for the player's clump.
const PLAYER_SLOT: f32 = 0.0;
const PLAYER_LAYER: f32 = 0.0;
/// Height of the bottom of the cloud core above the sand while carried (m).
const HOLD_HEIGHT: f32 = 0.12;
/// Workgroup size of the per-grain passes (grains and release).
const GRAIN_GROUP_SIZE: u32 = 256;
const CUT_GROUP_SIZE: u32 = 16;

const CUT_MODE_CAPTURE: f32 = 0.0;
const CUT_MODE_CARVE: f32 = 1.0;
const CARRY_MODE_HOLD: f32 = 0.0;
const CARRY_MODE_RELEASE: f32 = 1.0;
const CARRY_MODE_FINALISE: f32 = 2.0;
const GRAINS_MODE_HOLD: f32 = 0.0;
const GRAINS_MODE_INIT: f32 = 1.0;
const FIELD_MODE_CLEAR: f32 = 0.0;
const FIELD_MODE_SPLAT: f32 = 1.0;
const FIELD_MODE_RESOLVE: f32 = 2.0;

pub struct ClumpSystem {
	cut: vk::Pipeline,
	carry: vk::Pipeline,
	grains: vk::Pipeline,
	field: vk::Pipeline,
	release: vk::Pipeline,
	/// The grab button was down last frame (one press = one clump).
	grabbing: bool,
}

impl ClumpSystem {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			cut: make("sand_clump_cut.comp"),
			carry: make("sand_clump_carry.comp"),
			grains: make("sand_clump_grains.comp"),
			field: make("sand_clump_field.comp"),
			release: make("sand_clump_release.comp"),
			grabbing: false,
		}
	}

	/// Forgets the button state (the GPU clump buffer is cleared with the sand resources).
	pub fn reset(&mut self) {
		self.grabbing = false;
	}

	pub fn record(&mut self, frame: &SandFrame) {
		let tool = frame.tool;
		let grabbing = tool.mode == ToolMode::Grab;
		let pressed = grabbing && !self.grabbing;
		let released = !grabbing && self.grabbing;
		self.grabbing = grabbing;

		let aim_on_sand = tool.amount > 0.5;
		if pressed && aim_on_sand {
			self.record_cut(frame);
			self.record_grains(frame, GRAINS_MODE_INIT);
		}
		if grabbing {
			self.record_carry(frame, CARRY_MODE_HOLD);
			self.record_grains(frame, GRAINS_MODE_HOLD);
			self.record_field(frame);
		}
		if released {
			self.record_release(frame);
		}
	}

	fn record_cut(&self, frame: &SandFrame) {
		let tool = frame.tool;
		let cut = |mode: f32, groups: [u32; 3]| {
			let constants = push(
				[tool.aim_point.x, tool.aim_point.z, tool.radius, mode],
				[tool.aim_yaw, PLAYER_LAYER, PLAYER_SLOT, 0.0],
			);
			frame.dispatcher.compute_default(self.cut, frame.variant, &constants, groups);
		};
		let capture_groups = CLUMP_SURFACE_SIZE.div_ceil(CUT_GROUP_SIZE);
		cut(CUT_MODE_CAPTURE, [capture_groups, capture_groups, 1]);
		cut(CUT_MODE_CARVE, [1, 1, 1]);
	}

	fn record_carry(&self, frame: &SandFrame, mode: f32) {
		let tool = frame.tool;
		let aim_on_sand = if tool.amount > 0.5 { 1.0 } else { 0.0 };
		let constants = push_wide(
			[tool.aim_point.x, tool.aim_point.y, tool.aim_point.z, mode],
			[frame.frame_dt, aim_on_sand, HOLD_HEIGHT, PLAYER_SLOT],
			[0.0; 4],
		);
		frame.dispatcher.compute_default(self.carry, frame.variant, &constants, [1, 1, 1]);
	}

	fn record_grains(&self, frame: &SandFrame, mode: f32) {
		let constants = push([mode, frame.frame_dt, 0.0, 0.0], [0.0; 4]);
		let groups = CLUMP_GRAIN_CAPACITY.div_ceil(GRAIN_GROUP_SIZE);
		frame.dispatcher.compute_default(self.grains, frame.variant, &constants, [groups, 1, 1]);
	}

	fn record_field(&self, frame: &SandFrame) {
		let groups = CLUMP_FIELD_VOXELS.max(CLUMP_GRAIN_CAPACITY).div_ceil(GRAIN_GROUP_SIZE);
		for mode in [FIELD_MODE_CLEAR, FIELD_MODE_SPLAT, FIELD_MODE_RESOLVE] {
			let constants = push([mode, 0.0, 0.0, 0.0], [0.0; 4]);
			frame.dispatcher.compute_default(self.field, frame.variant, &constants, [groups, 1, 1]);
		}
	}

	fn record_release(&self, frame: &SandFrame) {
		self.record_carry(frame, CARRY_MODE_RELEASE);
		let constants = push([PLAYER_SLOT, 0.0, 0.0, 0.0], [0.0; 4]);
		let groups = CLUMP_GRAIN_CAPACITY.div_ceil(GRAIN_GROUP_SIZE);
		frame.dispatcher.compute_default(self.release, frame.variant, &constants, [groups, 1, 1]);
		self.record_carry(frame, CARRY_MODE_FINALISE);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in [self.cut, self.carry, self.grains, self.field, self.release] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
