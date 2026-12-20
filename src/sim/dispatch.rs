//! Helper that binds the global descriptor set and records compute dispatches.

use ash::vk;

use crate::vulkan::commands::memory_barrier;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::VulkanContext;

/// Records compute work into one command buffer for one frame in flight.
pub struct Dispatcher<'a> {
	pub context: &'a VulkanContext,
	pub descriptors: &'a GlobalDescriptors,
	pub command_buffer: vk::CommandBuffer,
	/// Dynamic offset of this frame's globals uniform slot.
	pub globals_offset: u32,
}

/// Four vec4 push constants.
pub type Push = [f32; 16];

pub fn push(p0: [f32; 4], p1: [f32; 4]) -> Push {
	let mut data = [0.0; 16];
	data[..4].copy_from_slice(&p0);
	data[4..8].copy_from_slice(&p1);
	data
}

/// Push constants using the third vec4 as well.
pub fn push_wide(p0: [f32; 4], p1: [f32; 4], p2: [f32; 4]) -> Push {
	let mut data = push(p0, p1);
	data[8..12].copy_from_slice(&p2);
	data
}

/// Push constants using all four vec4.
pub fn push_full(p0: [f32; 4], p1: [f32; 4], p2: [f32; 4], p3: [f32; 4]) -> Push {
	let mut data = push_wide(p0, p1, p2);
	data[12..16].copy_from_slice(&p3);
	data
}

impl<'a> Dispatcher<'a> {
	/// Binds descriptor set variant `variant`, pushes constants, dispatches, then barriers.
	pub fn compute(
		&self,
		bind_point: vk::PipelineBindPoint,
		pipeline: vk::Pipeline,
		variant: usize,
		constants: &Push,
		groups: [u32; 3],
	) {
		self.bind(bind_point, pipeline, variant, constants);
		unsafe {
			self.context.device.cmd_dispatch(self.command_buffer, groups[0], groups[1], groups[2]);
		}
		memory_barrier(self.context, self.command_buffer);
	}

	pub fn bind(
		&self,
		bind_point: vk::PipelineBindPoint,
		pipeline: vk::Pipeline,
		variant: usize,
		constants: &Push,
	) {
		unsafe {
			let device = &self.context.device;
			device.cmd_bind_pipeline(self.command_buffer, bind_point, pipeline);
			device.cmd_bind_descriptor_sets(
				self.command_buffer,
				bind_point,
				self.descriptors.pipeline_layout,
				0,
				&[self.descriptors.sets[variant]],
				&[self.globals_offset],
			);
			device.cmd_push_constants(
				self.command_buffer,
				self.descriptors.pipeline_layout,
				vk::ShaderStageFlags::ALL,
				0,
				bytemuck::cast_slice(constants),
			);
		}
	}

	pub fn compute_default(
		&self,
		pipeline: vk::Pipeline,
		variant: usize,
		constants: &Push,
		groups: [u32; 3],
	) {
		self.compute(vk::PipelineBindPoint::COMPUTE, pipeline, variant, constants, groups);
	}

	/// Like `compute_default`, with the group counts read by the GPU from `buffer` at `offset`
	/// (three u32, written by an earlier pass).
	pub fn compute_indirect(
		&self,
		pipeline: vk::Pipeline,
		variant: usize,
		constants: &Push,
		buffer: vk::Buffer,
		offset: vk::DeviceSize,
	) {
		self.bind(vk::PipelineBindPoint::COMPUTE, pipeline, variant, constants);
		unsafe {
			self.context.device.cmd_dispatch_indirect(self.command_buffer, buffer, offset);
		}
		memory_barrier(self.context, self.command_buffer);
	}
}
