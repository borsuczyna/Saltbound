//! Geometry clipmap parameters and draw call for the terrain (mesh is generated in terrain.vert).

use ash::vk;

use crate::sim::dispatch::{push, Push};
use crate::vulkan::VulkanContext;

/// Quads per side of every clipmap level (multiple of 4).
pub const CLIPMAP_QUADS: u32 = 256;
/// Level k has vertex spacing `finest * 2^k`; seven levels span the whole 160 m domain (213 m).
pub const CLIPMAP_LEVELS: u32 = 7;
/// Finest vertex spacing as a fraction of the sim cell (1/8 of 7.8 cm = 1 cm on the finest grid),
/// so footprints and cut lips of the fine relief near the camera are real geometry.
pub const FINEST_SPACING_PER_CELL: f32 = 0.125;

/// Push constants read by terrain.vert: quads per side, level count, finest spacing in cells.
pub fn clipmap_constants() -> Push {
	push([CLIPMAP_QUADS as f32, CLIPMAP_LEVELS as f32, FINEST_SPACING_PER_CELL, 0.0], [0.0; 4])
}

/// Records one instanced draw covering all clipmap levels.
pub fn record_clipmap_draw(context: &VulkanContext, command_buffer: vk::CommandBuffer) {
	unsafe {
		context
			.device
			.cmd_draw(command_buffer, CLIPMAP_QUADS * CLIPMAP_QUADS * 6, CLIPMAP_LEVELS, 0, 0);
	}
}
