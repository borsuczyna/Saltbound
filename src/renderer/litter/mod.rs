//! Ground cover on the GPU: the ground map, the soil tracer of the sand grid, the wash map and the
//! litter passes (shaders/litter). Per frame:
//!
//! 1. `record_params` (start of the frame): GroundParams for every pass that reads it, the sand
//!    simulation included (soil on or off),
//! 2. `record_prepare` (after the simulation): the wash of the litter by the swash, the cull of
//!    the three scatter grids and of the loose pieces into indirect draws (which also reports the
//!    stiff pieces whose ground was dug away), the branches near the player that should become
//!    bodies (`litter_wake.comp`), the pick under the reticle (all read back two frames later),
//! 3. `record_draw` (after the opaque pass): the litter meshes.

mod draw;
pub mod floor;
mod params;
pub mod resources;

use ash::vk;

use crate::renderer::frame_sync::FRAMES_IN_FLIGHT;
use crate::renderer::targets::RenderTargets;
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Buffer, VulkanContext};
use crate::world::ground_cover::ground_map::GroundMap;
use crate::world::ground_cover::branch_field::WAKE_REACH;
use crate::world::ground_cover::litter_kinds::LAYER_CELLS;
use crate::world::ground_cover::pick::PickAnswer;
use crate::world::ground_cover::GroundFrame;
pub use params::GroundClock;
use resources::{GroundResources, FALL_OFFSET, READBACK_BYTES, READBACK_OFFSET, WAKE_OFFSET, WASH_TEXELS};

/// Reach of each scatter grid relative to the draw distance; mirrors litterReach.
const LAYER_REACH: [f32; 3] = [1.0, 1.3, 2.0];

struct PickSlot {
	host: Buffer,
	asked: bool,
}

pub struct LitterRenderer {
	pub resources: GroundResources,
	wash: vk::Pipeline,
	cull: vk::Pipeline,
	settle: vk::Pipeline,
	pick: vk::Pipeline,
	wake: vk::Pipeline,
	draw: vk::Pipeline,
	slots: Vec<PickSlot>,
	/// Draw distance of the frame being recorded, for the size of the cull dispatches.
	reach: f32,
	enabled: bool,
}

impl LitterRenderer {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, layout: vk::PipelineLayout, sand_cells: u32, map_texels: u32) -> Self {
		let resources = GroundResources::new(context, pool, sand_cells, map_texels);
		let slots = (0..FRAMES_IN_FLIGHT)
			.map(|_| PickSlot { host: Buffer::readback(context, READBACK_BYTES, vk::BufferUsageFlags::TRANSFER_DST), asked: false })
			.collect();
		Self {
			resources,
			wash: create_compute_pipeline(context, layout, "litter_wash.comp"),
			cull: create_compute_pipeline(context, layout, "litter_cull.comp"),
			settle: create_compute_pipeline(context, layout, "litter_settle.comp"),
			pick: create_compute_pipeline(context, layout, "litter_pick.comp"),
			wake: create_compute_pipeline(context, layout, "litter_wake.comp"),
			draw: draw::create_pipeline(context, layout),
			slots,
			reach: 0.0,
			enabled: false,
		}
	}

	pub fn set_ground(&self, context: &VulkanContext, pool: vk::CommandPool, map: &GroundMap) {
		self.resources.set_ground(context, pool, map);
	}

	/// The answer of the pick of the frame that last used `slot`, with the pieces whose ground was
	/// dug away. Call after its fence signalled.
	pub fn collect(&mut self, slot: usize) -> Option<PickAnswer> {
		let source = &mut self.slots[slot];
		if !std::mem::take(&mut source.asked) {
			return None;
		}
		let values = source.host.read_slice::<f32>((READBACK_BYTES / 4) as usize);
		Some(PickAnswer::from_gpu(values))
	}

	/// Writes GroundParams; before anything that reads it this frame.
	pub fn record_params(&mut self, dispatcher: &Dispatcher, frame: &GroundFrame, clock: &GroundClock) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		let bytes = params::params_bytes(frame, clock, &self.resources.floor.layers);
		memory_barrier(context, command_buffer);
		unsafe { context.device.cmd_update_buffer(command_buffer, self.resources.params.buffer, 0, &bytes) };
		memory_barrier(context, command_buffer);
		self.reach = frame.settings.draw_distance.max(0.0);
		self.enabled = frame.settings.litter_density > 0.0;
	}

	/// Wash, cull, settle, wake and pick.
	pub fn record_prepare(&mut self, dispatcher: &Dispatcher, variant: usize, slot: usize) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		let none = push([0.0; 4], [0.0; 4]);
		let wash_groups = WASH_TEXELS.div_ceil(8);
		dispatcher.compute(vk::PipelineBindPoint::COMPUTE, self.wash, variant, &none, [wash_groups, wash_groups, 1]);
		dispatcher.gpu_mark("wash");
		let args: Vec<u8> = self.resources.empty_args.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
		unsafe {
			context.device.cmd_update_buffer(command_buffer, self.resources.draw.buffer, 0, &args);
			context.device.cmd_fill_buffer(command_buffer, self.resources.draw.buffer, FALL_OFFSET, 16, 0);
			context.device.cmd_fill_buffer(command_buffer, self.resources.draw.buffer, WAKE_OFFSET, 16, 0);
		}
		memory_barrier(context, command_buffer);
		if self.enabled {
			for (layer, (cell, scale)) in LAYER_CELLS.iter().zip(LAYER_REACH).enumerate() {
				let side = (2.0 * self.reach * scale / cell).ceil() as u32 + 2;
				let groups = (side * side).div_ceil(64);
				dispatcher.compute(vk::PipelineBindPoint::COMPUTE, self.cull, variant, &push([layer as f32, side as f32, 0.0, 0.0], [0.0; 4]), [groups, 1, 1]);
			}
		}
		let loose = crate::world::ground_cover::DYNAMIC_ITEMS as u32;
		dispatcher.compute(vk::PipelineBindPoint::COMPUTE, self.cull, variant, &push([3.0, 0.0, 0.0, 0.0], [0.0; 4]), [loose.div_ceil(64), 1, 1]);
		dispatcher.gpu_mark("cull");
		dispatcher.compute(vk::PipelineBindPoint::COMPUTE, self.settle, variant, &none, [1, 1, 1]);
		if self.enabled {
			let side = (2.0 * WAKE_REACH / LAYER_CELLS[2]).ceil() as u32 + 2;
			let groups = (side * side).div_ceil(64);
			dispatcher.compute(vk::PipelineBindPoint::COMPUTE, self.wake, variant, &push([side as f32, 0.0, 0.0, 0.0], [0.0; 4]), [groups, 1, 1]);
			dispatcher.gpu_mark("wake");
		}
		dispatcher.compute(vk::PipelineBindPoint::COMPUTE, self.pick, variant, &none, [1, 1, 1]);
		let target = &mut self.slots[slot];
		let region = vk::BufferCopy::default().src_offset(READBACK_OFFSET).size(READBACK_BYTES);
		unsafe { context.device.cmd_copy_buffer(command_buffer, self.resources.draw.buffer, target.host.buffer, &[region]) };
		target.asked = true;
		memory_barrier(context, command_buffer);
	}

	pub fn record_draw(&self, dispatcher: &Dispatcher, targets: &RenderTargets, variant: usize) {
		draw::record(dispatcher, self.draw, &self.resources, targets, variant);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in [self.wash, self.cull, self.settle, self.pick, self.wake, self.draw] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
		for slot in &self.slots {
			slot.host.destroy(context);
		}
		self.resources.destroy(context);
	}
}
