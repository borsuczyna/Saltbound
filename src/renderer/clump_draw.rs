//! Draws held and landing clumps as one merged sand body each: the iso-surface of the grains'
//! density field is ray-marched inside the density grid box of every clump field slot
//! (`shaders/terrain/sand_clump_surface.*`, one instance per slot). Grains inside that surface are
//! not drawn by the particle renderer. A box collapses outside the clip volume while its slot is
//! free, so the draw is recorded every frame without CPU state.

use ash::vk;

use super::targets::{DEPTH_FORMAT, HDR_FORMAT};
use crate::sim::dispatch::{push, Dispatcher};
use crate::sim::sand::resources::CLUMP_FIELD_SLOTS;
use crate::vulkan::pipeline::{create_graphics_pipeline, GraphicsDesc};
use crate::vulkan::VulkanContext;

/// Vertices of the density grid box (six faces, two triangles each).
const BOX_VERTICES: u32 = 36;

pub struct ClumpDraw {
	surface: vk::Pipeline,
}

impl ClumpDraw {
	pub fn new(context: &VulkanContext, layout: vk::PipelineLayout) -> Self {
		let colors = [HDR_FORMAT, HDR_FORMAT];
		let surface = GraphicsDesc::new("sand_clump_surface.vert", "sand_clump_surface.frag", &colors)
			.with_depth(DEPTH_FORMAT, true, true);
		Self { surface: create_graphics_pipeline(context, layout, &surface) }
	}

	/// Records the clump draw inside the opaque render pass.
	pub fn record(&self, dispatcher: &Dispatcher, variant: usize) {
		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.surface, variant, &none);
		unsafe { dispatcher.context.device.cmd_draw(dispatcher.command_buffer, BOX_VERTICES, CLUMP_FIELD_SLOTS as u32, 0, 0) };
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe { context.device.destroy_pipeline(self.surface, None) };
	}
}
