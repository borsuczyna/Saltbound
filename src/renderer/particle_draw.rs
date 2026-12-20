//! Draws the alive sand particles as impostors inside the opaque pass (after the rock, before
//! the scene copy for water refraction). One non-instanced indirect draw: the particle system's
//! finalize pass writes `6 * alive` vertices into the control block, so nothing is drawn (and
//! nothing costs) when no particle is alive.

use ash::vk;

use super::targets::{DEPTH_FORMAT, HDR_FORMAT};
use crate::sim::dispatch::{push, Dispatcher};
use crate::sim::sand::particle_buffers::DRAW_ARGS_OFFSET;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::{create_graphics_pipeline, GraphicsDesc};
use crate::vulkan::VulkanContext;

/// Bytes between consecutive VkDrawIndirectCommand records (only one is drawn).
const DRAW_COMMAND_STRIDE: u32 = 16;

pub struct ParticleDraw {
	pipeline: vk::Pipeline,
}

impl ParticleDraw {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		let colors = [HDR_FORMAT, HDR_FORMAT];
		let description =
			GraphicsDesc::new("sand_particle.vert", "sand_particle.frag", &colors).with_depth(DEPTH_FORMAT, true, true);
		Self { pipeline: create_graphics_pipeline(context, descriptors.pipeline_layout, &description) }
	}

	/// Records the indirect draw; must be called inside the opaque rendering pass.
	pub fn record(&self, dispatcher: &Dispatcher, variant: usize, particle_control: vk::Buffer) {
		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.pipeline, variant, &none);
		unsafe {
			dispatcher.context.device.cmd_draw_indirect(
				dispatcher.command_buffer,
				particle_control,
				DRAW_ARGS_OFFSET,
				1,
				DRAW_COMMAND_STRIDE,
			);
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe { context.device.destroy_pipeline(self.pipeline, None) };
	}
}
