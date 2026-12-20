//! GPU images and buffers of the grains and the sand in hand (particles, clumps). The fine relief
//! and the height changes the grains hand to the ground live in `sim::sand_relief::resources`.

use ash::vk;

use super::particle_buffers::ParticleBuffers;
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::image::ImageDesc;
use crate::vulkan::{Buffer, Image, VulkanContext};

/// Bytes per particle: four vec4 (see `SandParticle` in shaders/common/sand_particles.glsl).
pub const PARTICLE_STRIDE: u64 = 64;
/// Size of the particle control block (see `SandParticleControl`).
pub const PARTICLE_CONTROL_SIZE: u64 = 4096;
/// Size of the clump buffer (see `SandClumps` in shaders/common/sand_clump.glsl).
pub const CLUMP_BUFFER_SIZE: u64 = 4096;
/// Held clump surface layers and texels per side (SAND_CLUMP_CAPACITY / SAND_CLUMP_SURFACE_SIZE).
pub const CLUMP_CAPACITY: u32 = 4;
pub const CLUMP_SURFACE_SIZE: u32 = 128;
/// Most grains (particles) one clump is cut into (SAND_CLUMP_MAX_GRAINS).
pub const CLUMP_MAX_GRAINS: u32 = 49152;
/// Clump slots with a density grid (SAND_CLUMP_FIELD_SLOTS).
pub const CLUMP_FIELD_SLOTS: usize = 2;
/// Voxels of one clump density grid (SAND_CLUMP_FIELD_SIZE^3).
pub const CLUMP_FIELD_VOXELS: u32 = 64 * 64 * 64;
/// Bytes of one slot of `SandClumpField`: splatted and smoothed fraction per voxel (4 bytes each),
/// plus weight, anchor x and anchor z (4 bytes each) per voxel of the half-resolution anchor grid.
const CLUMP_FIELD_SLOT_BYTES: u64 = 2 * 4 * CLUMP_FIELD_VOXELS as u64 + 3 * 4 * (CLUMP_FIELD_VOXELS / 8) as u64;

/// Particle pool size for a sim grid resolution.
pub fn particle_capacity_for(sim_resolution: u32) -> u32 {
	if sim_resolution >= 1536 {
		1 << 20
	} else if sim_resolution >= 1024 {
		1 << 19
	} else {
		1 << 18
	}
}

pub struct SandResources {
	pub particle_capacity: u32,
	pub clump_surface: Image,
	pub particles: Buffer,
	pub particle_control: Buffer,
	pub clumps: Buffer,
	/// Private buffers of the particle system (bindings 106-109).
	pub particle_buffers: ParticleBuffers,
	/// Density grids of the clump field slots (binding 104).
	pub clump_field: Buffer,
}

impl SandResources {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, sim_resolution: u32) -> Self {
		let particle_capacity = particle_capacity_for(sim_resolution);
		let usage = vk::ImageUsageFlags::STORAGE
			| vk::ImageUsageFlags::SAMPLED
			| vk::ImageUsageFlags::TRANSFER_SRC
			| vk::ImageUsageFlags::TRANSFER_DST;
		let storage_buffer = |size: u64| {
			Buffer::device_local(
				context,
				size,
				vk::BufferUsageFlags::STORAGE_BUFFER
					| vk::BufferUsageFlags::INDIRECT_BUFFER
					| vk::BufferUsageFlags::TRANSFER_SRC
					| vk::BufferUsageFlags::TRANSFER_DST,
			)
		};

		let resources = Self {
			particle_capacity,
			clump_surface: Image::new(
				context,
				&ImageDesc::new_2d_array(
					CLUMP_SURFACE_SIZE,
					CLUMP_SURFACE_SIZE,
					CLUMP_CAPACITY,
					vk::Format::R32G32B32A32_SFLOAT,
					usage,
				),
			),
			particles: storage_buffer(particle_capacity as u64 * PARTICLE_STRIDE),
			particle_control: storage_buffer(PARTICLE_CONTROL_SIZE),
			clumps: storage_buffer(CLUMP_BUFFER_SIZE),
			particle_buffers: ParticleBuffers::new(context, particle_capacity),
			clump_field: storage_buffer(
				CLUMP_FIELD_SLOTS as u64 * CLUMP_FIELD_SLOT_BYTES,
			),
		};
		resources.initialise(context, pool);
		resources
	}

	fn images(&self) -> [&Image; 1] {
		[&self.clump_surface]
	}

	/// Clears every image and buffer and writes the particle capacity into the control block.
	pub fn initialise(&self, context: &VulkanContext, pool: vk::CommandPool) {
		submit_once(context, pool, |command_buffer| unsafe {
			let device = &context.device;
			let zero = vk::ClearColorValue { uint32: [0; 4] };
			for image in self.images() {
				transition_image(context, command_buffer, image, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
				device.cmd_clear_color_image(
					command_buffer,
					image.image,
					vk::ImageLayout::GENERAL,
					&zero,
					&[image.subresource_range()],
				);
			}
			for buffer in [&self.particles, &self.particle_control, &self.clumps, &self.clump_field] {
				device.cmd_fill_buffer(command_buffer, buffer.buffer, 0, vk::WHOLE_SIZE, 0);
			}
			device.cmd_fill_buffer(command_buffer, self.particle_control.buffer, 0, 4, self.particle_capacity);
		});
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in self.images() {
			image.destroy(context);
		}
		self.particles.destroy(context);
		self.particle_control.destroy(context);
		self.clumps.destroy(context);
		self.particle_buffers.destroy(context);
		self.clump_field.destroy(context);
	}
}
