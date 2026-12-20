//! Sand volume audit (developer check, `SALTBOUND_SAND_AUDIT=1`): reads the GPU statistics after a
//! screenshot and prints where the sand of the clumps went. The cut volume of every clump must
//! equal the volume its particles carried (emitted), and emitted sand is either deposited back
//! into the heightfield or still alive as particles. Also counts the clump grains drawn as single
//! particle impostors (the rest is covered by the merged clump surface).

use ash::vk;

use super::resources::{SandResources, PARTICLE_STRIDE};
use crate::vulkan::commands::submit_once;
use crate::vulkan::{Buffer, VulkanContext};

/// Fixed point of the volume statistics words (1e-9 m^3).
const STATISTICS_UNIT: f64 = 1.0e-9;
/// Byte offsets in the particle control block (see `SandParticleControl`).
const ALIVE_COUNT_OFFSET: usize = 8;
const EMITTED_VOLUME_OFFSET: usize = 160 + 4 * 36;
const DEPOSITED_VOLUME_OFFSET: usize = 160 + 4 * 37;
/// Byte offset of the cut volume total in the clump buffer (`SandClumps.control.y`).
const CUT_VOLUME_OFFSET: usize = 4;
/// Float offsets inside one particle: position.w (volume), tag.x (owning clump slot + 1).
const PARTICLE_VOLUME_FLOAT: usize = 3;
const PARTICLE_TAG_FLOAT: usize = 12;
/// Bytes of the per-particle lighting terms and the float holding the ambient term (< 0 = not drawn).
const LIGHT_STRIDE: u64 = 16;
const LIGHT_AMBIENT_FLOAT: usize = 3;

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
	u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

/// Copies the first `size` bytes of a device buffer to the host.
fn download(context: &VulkanContext, pool: vk::CommandPool, source: &Buffer, size: u64) -> Vec<u8> {
	let size = size.max(4);
	let staging = Buffer::readback(context, size, vk::BufferUsageFlags::TRANSFER_DST);
	submit_once(context, pool, |command_buffer| unsafe {
		let region = vk::BufferCopy::default().size(size);
		context.device.cmd_copy_buffer(command_buffer, source.buffer, staging.buffer, &[region]);
	});
	let bytes = staging.read_slice::<u8>(size as usize).to_vec();
	staging.destroy(context);
	bytes
}

/// Prints the volume balance. The device must be idle.
pub fn print_volume_audit(context: &VulkanContext, pool: vk::CommandPool, resources: &SandResources) {
	let control = download(context, pool, &resources.particle_control, 4096);
	let clumps = download(context, pool, &resources.clumps, 16);
	let alive = read_u32(&control, ALIVE_COUNT_OFFSET).min(resources.particle_capacity);
	let particles = download(context, pool, &resources.particles, alive as u64 * PARTICLE_STRIDE);
	let light = download(context, pool, &resources.particle_buffers.light, alive as u64 * LIGHT_STRIDE);
	let light: &[f32] = bytemuck::cast_slice(&light[..alive as usize * LIGHT_STRIDE as usize]);

	let floats: &[f32] = bytemuck::cast_slice(&particles[..alive as usize * PARTICLE_STRIDE as usize]);
	let mut alive_volume = 0.0f64;
	let mut tagged_volume = 0.0f64;
	let mut tagged_visible = 0u32;
	for (particle, terms) in floats.chunks_exact(PARTICLE_STRIDE as usize / 4).zip(light.chunks_exact(4)) {
		let volume = particle[PARTICLE_VOLUME_FLOAT].max(0.0) as f64;
		alive_volume += volume;
		if particle[PARTICLE_TAG_FLOAT] > 0.5 {
			tagged_volume += volume;
			if terms[LIGHT_AMBIENT_FLOAT] >= 0.0 {
				tagged_visible += 1;
			}
		}
	}

	let cut = read_u32(&clumps, CUT_VOLUME_OFFSET) as f64 * STATISTICS_UNIT;
	let emitted = read_u32(&control, EMITTED_VOLUME_OFFSET) as f64 * STATISTICS_UNIT;
	let deposited = read_u32(&control, DEPOSITED_VOLUME_OFFSET) as f64 * STATISTICS_UNIT;
	let to_cm3 = 1.0e6;
	println!(
		"sand audit: cut {:.3} cm3 | emitted {:.3} cm3 | deposited {:.3} cm3 | alive {:.3} cm3 ({} particles, clump grains {:.3} cm3, {} of them drawn as particles) | emitted - deposited - alive {:+.4} cm3",
		cut * to_cm3,
		emitted * to_cm3,
		deposited * to_cm3,
		alive_volume * to_cm3,
		alive,
		tagged_volume * to_cm3,
		tagged_visible,
		(emitted - deposited - alive_volume) * to_cm3,
	);
}
