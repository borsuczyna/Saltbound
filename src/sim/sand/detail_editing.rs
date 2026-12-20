//! Edits of the detail window: tool stamps, footprints, rock contact and granular relaxation.
//!
//! Per frame (after the coarse -> detail sync):
//! 1. reset the work buffer (tile list, stamp scratch sums);
//! 2. record every stamp of the frame (MEASURE + APPLY, see `sand_detail_stamp.comp`);
//! 3. build the active tile list and book the inventory volumes (`sand_detail_tiles.comp`);
//! 4. relax the active tiles (`sand_detail_relax.comp`, see `detail_relaxation.rs`).

use ash::vk;
use glam::Vec3;

use super::detail_relaxation::DetailRelaxation;
use super::detail_resources::STAMP_SLOT_COUNT;
use super::detail_stamps::Stamp;
use super::footsteps::FootstepTracker;
use super::SandFrame;
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

pub struct DetailEditing {
	stamp_pipeline: vk::Pipeline,
	relaxation: DetailRelaxation,
	footsteps: FootstepTracker,
	/// Rock position whose contact bowl has been stamped.
	stamped_rock: Option<Vec3>,
}

impl DetailEditing {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		Self {
			stamp_pipeline: create_compute_pipeline(context, descriptors.pipeline_layout, "sand_detail_stamp.comp"),
			relaxation: DetailRelaxation::new(context, descriptors),
			footsteps: FootstepTracker::new(),
			stamped_rock: None,
		}
	}

	/// Forgets the gait and the rock contact (the detail window is rebuilt).
	pub fn reset(&mut self) {
		self.footsteps.reset();
		self.stamped_rock = None;
	}

	pub fn record(&mut self, frame: &SandFrame) {
		let dispatcher = frame.dispatcher;
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		frame.resources.editing.record_frame_reset(context, command_buffer);
		memory_barrier(context, command_buffer);

		let stamps = self.collect_stamps(frame);
		for (slot, stamp) in stamps.iter().take(STAMP_SLOT_COUNT).enumerate() {
			self.record_stamp(frame, stamp, slot);
		}

		self.relaxation.record(frame);
	}

	/// Every stamp of this frame: the tool brush, new footprints and the rock contact.
	fn collect_stamps(&mut self, frame: &SandFrame) -> Vec<Stamp> {
		let mut stamps = Vec::new();
		if let Some(stamp) = Stamp::from_tool(frame.tool, frame.window) {
			stamps.push(stamp);
		}

		let prints = self.footsteps.update(frame.player_feet, frame.player_walking, frame.frame_dt);
		stamps.extend(prints);

		if let Some(rock) = frame.rock.filter(|rock| self.stamped_rock != Some(*rock)) {
			let stamp = Stamp::rock_contact(rock);
			if stamp.texel_box(frame.window).is_some() {
				stamps.push(stamp);
				self.stamped_rock = Some(rock);
			}
		}
		stamps
	}

	fn record_stamp(&self, frame: &SandFrame, stamp: &Stamp, slot: usize) {
		let Some((first_texel, size)) = stamp.texel_box(frame.window) else { return };
		let groups = [(size.x as u32).div_ceil(8), (size.y as u32).div_ceil(8), 1];
		let dispatcher = frame.dispatcher;
		if stamp.kind.needs_measure() {
			let measure = stamp.push_constants(first_texel, true, slot);
			dispatcher.compute_default(self.stamp_pipeline, frame.variant, &measure, groups);
		}
		let apply = stamp.push_constants(first_texel, false, slot);
		dispatcher.compute_default(self.stamp_pipeline, frame.variant, &apply, groups);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe { context.device.destroy_pipeline(self.stamp_pipeline, None) };
		self.relaxation.destroy(context);
	}
}
