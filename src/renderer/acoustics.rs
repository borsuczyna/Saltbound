//! GPU acoustic analysis: one compute shader (two dispatches) that reduces the water state around
//! the listener into the acoustic descriptor grid, plus its never-blocking readback.
//!
//! The device buffer (binding 130) is cleared, filled by `acoustic_analysis.comp` and copied into
//! the host buffer of the current frame slot. The host copy is read after that slot's fence has
//! been waited on by `Renderer::render`, exactly like the counter / window readback.

use ash::vk;
use glam::{Vec2, Vec3};

use super::frame_sync::FRAMES_IN_FLIGHT;
use crate::audio::descriptors::{ACOUSTIC_BIN_COUNT, NEAR_RADIUS};
use crate::sim::dispatch::{Dispatcher, Push};
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Buffer, VulkanContext};

/// Samples covered by one workgroup along each axis (16 invocations x 2 samples).
const SAMPLES_PER_GROUP_EDGE: u32 = 32;
/// Spacing (m) of the far-field samples; each sample stands for a square of this size.
const FAR_SAMPLE_SPACING: f32 = 0.75;
const BIN_BYTES: u64 = (ACOUSTIC_BIN_COUNT * 4) as u64;

/// Raw descriptor bins of one finished frame and the listener they were measured from.
pub struct AcousticReadback {
	pub listener: Vec3,
	pub bins: Vec<u32>,
}

struct AcousticSlot {
	host: Buffer,
	listener: Vec3,
	valid: bool,
}

pub struct AcousticAnalysis {
	pipeline: vk::Pipeline,
	pub bins: Buffer,
	slots: Vec<AcousticSlot>,
}

/// Listener and scene inputs of the analysis for one frame.
pub struct AcousticInput {
	pub listener: Vec3,
	pub rock: Option<Vec3>,
	pub frame_index: u32,
}

impl AcousticAnalysis {
	pub fn new(context: &VulkanContext, pipeline_layout: vk::PipelineLayout) -> Self {
		let bins = Buffer::device_local(
			context,
			BIN_BYTES,
			vk::BufferUsageFlags::STORAGE_BUFFER
				| vk::BufferUsageFlags::TRANSFER_SRC
				| vk::BufferUsageFlags::TRANSFER_DST,
		);
		let slots = (0..FRAMES_IN_FLIGHT)
			.map(|_| AcousticSlot {
				host: Buffer::readback(context, BIN_BYTES, vk::BufferUsageFlags::TRANSFER_DST),
				listener: Vec3::ZERO,
				valid: false,
			})
			.collect();

		Self { pipeline: create_compute_pipeline(context, pipeline_layout, "acoustic_analysis.comp"), bins, slots }
	}

	/// Clears the bins, runs the near and far passes and queues the copy into `slot`.
	pub fn record(
		&mut self,
		dispatcher: &Dispatcher,
		variant: usize,
		slot: usize,
		resolution: u32,
		domain_size: f32,
		input: &AcousticInput,
	) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		unsafe { context.device.cmd_fill_buffer(command_buffer, self.bins.buffer, 0, BIN_BYTES, 0) };
		memory_barrier(context, command_buffer);

		let cell_size = domain_size / resolution as f32;
		let window_size = ((2.0 * NEAR_RADIUS / cell_size).ceil() as u32 + 2).min(resolution);
		let listener_cell = (Vec2::new(input.listener.x, input.listener.z) + Vec2::splat(0.5 * domain_size)) / cell_size;
		let window_origin = (listener_cell - Vec2::splat(0.5 * window_size as f32)).floor();
		let far_stride = (FAR_SAMPLE_SPACING / cell_size).round().max(1.0);
		let rock = input.rock.map_or([0.0; 4], |centre| [centre.x, centre.y, centre.z, 1.0]);

		let near = Self::constants(input, 0.0, [window_origin.x, window_origin.y, 1.0, window_size as f32], rock);
		let near_groups = window_size.div_ceil(SAMPLES_PER_GROUP_EDGE);
		dispatcher.compute_default(self.pipeline, variant, &near, [near_groups, near_groups, 1]);

		let far_samples = (resolution as f32 / far_stride).ceil() as u32;
		let far = Self::constants(input, 1.0, [0.0, 0.0, far_stride, far_samples as f32], rock);
		let far_groups = far_samples.div_ceil(SAMPLES_PER_GROUP_EDGE);
		dispatcher.compute_default(self.pipeline, variant, &far, [far_groups, far_groups, 1]);

		let target = &mut self.slots[slot];
		let region = vk::BufferCopy::default().size(BIN_BYTES);
		unsafe { context.device.cmd_copy_buffer(command_buffer, self.bins.buffer, target.host.buffer, &[region]) };
		target.listener = input.listener;
		target.valid = true;
	}

	fn constants(input: &AcousticInput, pass: f32, window: [f32; 4], rock: [f32; 4]) -> Push {
		let listener = input.listener;
		let mut data = [0.0; 16];
		data[..4].copy_from_slice(&[listener.x, listener.y, listener.z, pass]);
		data[4..8].copy_from_slice(&window);
		data[8..12].copy_from_slice(&rock);
		data[12] = input.frame_index as f32;
		data
	}

	/// Descriptor of the frame that last used `slot`. Call only after that slot's fence signalled.
	pub fn collect(&self, slot: usize) -> Option<AcousticReadback> {
		let source = &self.slots[slot];
		source.valid.then(|| AcousticReadback {
			listener: source.listener,
			bins: source.host.read_slice::<u32>(ACOUSTIC_BIN_COUNT).to_vec(),
		})
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe { context.device.destroy_pipeline(self.pipeline, None) };
		self.bins.destroy(context);
		for slot in &self.slots {
			slot.host.destroy(context);
		}
	}
}
