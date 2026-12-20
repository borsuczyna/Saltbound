//! Granular relaxation of the detail window on active tiles only: builds the active tile list
//! (`sand_detail_tiles.comp`), then runs pair sweeps over it with indirect dispatches
//! (`sand_detail_relax.comp`). With no active tile every dispatch has zero groups.

use ash::vk;

use super::detail_resources::ACTIVITY_TILE;
use super::SandFrame;
use crate::sim::dispatch::push;
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::VulkanContext;

/// Full sweeps (4 pair directions x 2 parities) per frame. Dry heaps slump in ~0.2 s.
const SWEEPS_PER_FRAME: u32 = 2;
/// Fraction of the excess over the critical slope moved per pair visit.
const TRANSFER_RATE: f32 = 0.8;
const PAIR_DIRECTIONS: u32 = 4;

pub struct DetailRelaxation {
	tiles_pipeline: vk::Pipeline,
	relax_pipeline: vk::Pipeline,
}

impl DetailRelaxation {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self { tiles_pipeline: make("sand_detail_tiles.comp"), relax_pipeline: make("sand_detail_relax.comp") }
	}

	/// Builds the tile list (and books the stamp volumes), then relaxes the listed tiles.
	pub fn record(&self, frame: &SandFrame) {
		let window = frame.window;
		let first_tile = window.origin_texel() / ACTIVITY_TILE as i32;
		let tiles_to_scan = window.resolution / ACTIVITY_TILE + 1;
		let constants = push([first_tile.x as f32, first_tile.y as f32, tiles_to_scan as f32, 0.0], [0.0; 4]);
		let groups = tiles_to_scan.div_ceil(8);
		frame.dispatcher.compute_default(self.tiles_pipeline, frame.variant, &constants, [groups, groups, 1]);

		for _ in 0..SWEEPS_PER_FRAME {
			for direction in 0..PAIR_DIRECTIONS {
				for parity in 0..2 {
					self.record_pass(frame, direction, parity);
				}
			}
		}
	}

	fn record_pass(&self, frame: &SandFrame, direction: u32, parity: u32) {
		let dispatcher = frame.dispatcher;
		let constants = push([direction as f32, parity as f32, TRANSFER_RATE, 0.0], [0.0; 4]);
		dispatcher.bind(vk::PipelineBindPoint::COMPUTE, self.relax_pipeline, frame.variant, &constants);
		unsafe {
			dispatcher.context.device.cmd_dispatch_indirect(
				dispatcher.command_buffer,
				frame.resources.editing.work.buffer,
				0,
			);
		}
		memory_barrier(dispatcher.context, dispatcher.command_buffer);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe {
			context.device.destroy_pipeline(self.tiles_pipeline, None);
			context.device.destroy_pipeline(self.relax_pipeline, None);
		}
	}
}
