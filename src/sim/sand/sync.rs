//! Two-way synchronisation between the coarse sim heightfield and the detail window.

use ash::vk;

use super::SandFrame;
use crate::sim::dispatch::push;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

const MODE_MEASURE: f32 = 0.0;
const MODE_APPLY: f32 = 1.0;
const MODE_RESOLVE: f32 = 2.0;

pub struct DetailSync {
	pipeline: vk::Pipeline,
}

impl DetailSync {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		Self { pipeline: create_compute_pipeline(context, descriptors.pipeline_layout, "sand_detail_sync.comp") }
	}

	fn dispatch(&self, frame: &SandFrame, mode: f32) {
		let window = frame.window;
		let origin = window.origin_cell();
		let (previous, reset) = window.previous_origin();
		let constants = push(
			[origin.x as f32, origin.y as f32, previous.x as f32, previous.y as f32],
			[mode, reset as u32 as f32, 0.0, 0.0],
		);
		frame.dispatcher.compute_default(self.pipeline, frame.variant, &constants, window.cell_groups());
	}

	/// Records coarse changes and pushes them (or a fresh initialisation) into the detail grid.
	pub fn record_measure_and_apply(&self, frame: &SandFrame) {
		self.dispatch(frame, MODE_MEASURE);
		self.dispatch(frame, MODE_APPLY);
	}

	/// Averages every detail block back into its sim cell.
	pub fn record_resolve(&self, frame: &SandFrame) {
		self.dispatch(frame, MODE_RESOLVE);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe { context.device.destroy_pipeline(self.pipeline, None) };
	}
}
