//! Edits of the detail window: tool stamps, footprints, rock contacts and granular relaxation.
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
use super::detail_stamps::{window_interior_contains, Stamp, StampPass};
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
	/// Per rock instance: the centre its resting contact was stamped at, while the contact is
	/// still in the window (cleared when the rock moves or its contact leaves the window interior,
	/// whose re-entered blocks are rebuilt from the coarse field).
	stamped_rocks: Vec<Option<Vec3>>,
}

/// Resting contacts stamped per frame at most (spreads the start-up and window moves).
const ROCK_CONTACTS_PER_FRAME: usize = 4;
/// A resting rock that moved farther than this is stamped again (m).
const ROCK_RESTAMP_DISTANCE: f32 = 0.01;

impl DetailEditing {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		Self {
			stamp_pipeline: create_compute_pipeline(context, descriptors.pipeline_layout, "sand_detail_stamp.comp"),
			relaxation: DetailRelaxation::new(context, descriptors),
			footsteps: FootstepTracker::new(),
			stamped_rocks: Vec::new(),
		}
	}

	/// Forgets the gait and the rock contacts (the detail window is rebuilt).
	pub fn reset(&mut self) {
		self.footsteps.reset();
		self.stamped_rocks.clear();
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

	/// Every stamp of this frame: the tool brush, new footprints, imprints of moving rocks and
	/// resting rock contacts that are not stamped yet.
	fn collect_stamps(&mut self, frame: &SandFrame) -> Vec<Stamp> {
		let mut stamps = Vec::new();
		if let Some(stamp) = Stamp::from_tool(frame.tool, frame.window) {
			stamps.push(stamp);
		}

		let prints = self.footsteps.update(frame.player_feet, frame.player_walking, frame.frame_dt);
		stamps.extend(prints);

		for imprint in &frame.rocks.imprints {
			let stamp = Stamp::rock_body(imprint);
			if window_interior_contains(frame.window, stamp.center, stamp.extent) {
				stamps.push(stamp);
			}
		}
		self.collect_rock_contacts(frame, &mut stamps);
		stamps
	}

	/// Resting contacts: each rock once while it lies still with its whole contact inside the
	/// window interior. The contact is a target shape, so stamping it again does no harm.
	fn collect_rock_contacts(&mut self, frame: &SandFrame, stamps: &mut Vec<Stamp>) {
		let sites = &frame.rocks.sites;
		self.stamped_rocks.resize(sites.len(), None);
		let mut budget = ROCK_CONTACTS_PER_FRAME.min(STAMP_SLOT_COUNT.saturating_sub(stamps.len()));
		for site in sites {
			let stamp = Stamp::rock_contact(site);
			let stamped = &mut self.stamped_rocks[site.instance];
			let inside = site.at_rest && window_interior_contains(frame.window, stamp.center, stamp.extent);
			let unchanged = stamped.is_some_and(|center| center.distance(site.center) < ROCK_RESTAMP_DISTANCE);
			if !inside {
				*stamped = None;
			} else if !unchanged && budget > 0 {
				stamps.push(stamp);
				*stamped = Some(site.center);
				budget -= 1;
			}
		}
	}

	fn record_stamp(&self, frame: &SandFrame, stamp: &Stamp, slot: usize) {
		let Some((first_texel, size)) = stamp.texel_box(frame.window) else { return };
		let groups = [(size.x as u32).div_ceil(8), (size.y as u32).div_ceil(8), 1];
		let dispatcher = frame.dispatcher;
		if stamp.kind.needs_contact() {
			let contact = stamp.push_constants(first_texel, StampPass::Contact, slot);
			dispatcher.compute_default(self.stamp_pipeline, frame.variant, &contact, groups);
		}
		if stamp.kind.needs_measure() {
			let measure = stamp.push_constants(first_texel, StampPass::Measure, slot);
			dispatcher.compute_default(self.stamp_pipeline, frame.variant, &measure, groups);
		}
		let apply = stamp.push_constants(first_texel, StampPass::Apply, slot);
		dispatcher.compute_default(self.stamp_pipeline, frame.variant, &apply, groups);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe { context.device.destroy_pipeline(self.stamp_pipeline, None) };
		self.relaxation.destroy(context);
	}
}
