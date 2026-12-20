//! GPU buffers private to the particle system (bindings 106-109) and the byte layout of the
//! owner-defined part of the particle control block (mirrors `shaders/common/sand_particles.glsl`).

use ash::vk;

use super::resources::PARTICLE_STRIDE;
use crate::vulkan::{Buffer, VulkanContext};

/// Byte offset of `words[0]` in the control block (4 uint + uvec4 + 8 vec4 before it).
const CONTROL_WORDS_OFFSET: u64 = 160;

/// Byte offset of `words[index]`.
const fn control_word(index: u64) -> u64 {
	CONTROL_WORDS_OFFSET + 4 * index
}

/// Indirect dispatch arguments (uvec3) inside the control block.
pub const SIMULATE_ARGS_OFFSET: u64 = control_word(0);
pub const GATHER_ARGS_OFFSET: u64 = control_word(4);
pub const DETAIL_DEPOSIT_ARGS_OFFSET: u64 = control_word(8);
pub const COARSE_DEPOSIT_ARGS_OFFSET: u64 = control_word(12);
/// `drawIndirect` (vertexCount, instanceCount, firstVertex, firstInstance).
pub const DRAW_ARGS_OFFSET: u64 = 16;

/// Hash slots of the surface layer grid (LAYER_TABLE_SIZE), two uint channels each.
const LAYER_TABLE_SIZE: u64 = 1 << 18;
const LAYER_BYTES: u64 = LAYER_TABLE_SIZE * 2 * 4;
/// Sun-space opacity map texels (SAND_SHADOW_SIZE^2), three uint channels each.
const SHADOW_TEXELS: u64 = 256 * 256;
/// Bytes of the per-particle lighting terms (one vec4 per particle).
const LIGHT_STRIDE: u64 = 16;

pub struct ParticleBuffers {
	/// Compaction target of the simulation pass (binding 106).
	pub scratch: Buffer,
	/// Sun-space opacity map (binding 107).
	pub shadow: Buffer,
	/// Hashed surface layer grid (binding 108).
	pub layer: Buffer,
	/// Per-particle lighting terms (binding 109).
	pub light: Buffer,
}

impl ParticleBuffers {
	pub fn new(context: &VulkanContext, capacity: u32) -> Self {
		let storage = |size: u64| {
			Buffer::device_local(
				context,
				size,
				vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
			)
		};
		Self {
			scratch: storage(capacity as u64 * PARTICLE_STRIDE),
			shadow: storage(SHADOW_TEXELS * 3 * 4),
			layer: storage(LAYER_BYTES),
			light: storage(capacity as u64 * LIGHT_STRIDE),
		}
	}

	/// Clears the per-frame accumulation grids: layer thickness, and the shadow map's optical
	/// depth, nearest depth (max, starts at 0) and farthest depth (min, starts at all ones).
	pub fn record_clear(&self, context: &VulkanContext, command_buffer: vk::CommandBuffer) {
		let channel = SHADOW_TEXELS * 4;
		unsafe {
			let device = &context.device;
			device.cmd_fill_buffer(command_buffer, self.layer.buffer, 0, LAYER_BYTES, 0);
			device.cmd_fill_buffer(command_buffer, self.shadow.buffer, 0, 2 * channel, 0);
			device.cmd_fill_buffer(command_buffer, self.shadow.buffer, 2 * channel, channel, u32::MAX);
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for buffer in [&self.scratch, &self.shadow, &self.layer, &self.light] {
			buffer.destroy(context);
		}
	}
}
