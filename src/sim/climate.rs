//! Wave climate shared between the solver's wave-maker and the open-ocean surface (binding 110).
//!
//! The water pass renders the swell outside the simulation domain with the same trains and the same
//! clock as the wave-maker, so swell lines continue from the horizon into the simulated surface. The
//! values change every frame, so they are written into the command buffer (`vkCmdUpdateBuffer`) right
//! after the simulation passes and are therefore ordered with the frame's own GPU work.

use ash::vk;
use bytemuck::{Pod, Zeroable};

use super::big_wave::BigWave;
use super::dispatch::Dispatcher;
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::{Buffer, VulkanContext};

/// GPU layout of `WaterClimate` in `shaders/common/bindings.glsl` (std430).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct WaterClimate {
	/// Amplitude (m), period (s), swell clock (s of solver time), unused.
	pub swell: [f32; 4],
	/// Big solitary wave: arrival clock (s), height (m), period (s), unused (height 0 = none).
	pub big_wave: [f32; 4],
}

impl WaterClimate {
	pub fn new(swell_amplitude: f32, swell_period: f32, swell_clock: f32, big_wave: BigWave) -> Self {
		Self { swell: [swell_amplitude, swell_period, swell_clock, 0.0], big_wave: big_wave.gpu_parameters() }
	}
}

pub fn create_climate_buffer(context: &VulkanContext) -> Buffer {
	Buffer::device_local(
		context,
		std::mem::size_of::<WaterClimate>() as vk::DeviceSize,
		vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
	)
}

/// Records the climate update for this frame, followed by a barrier for the passes that read it.
pub fn record_climate_update(dispatcher: &Dispatcher, buffer: &Buffer, climate: &WaterClimate) {
	unsafe {
		dispatcher.context.device.cmd_update_buffer(
			dispatcher.command_buffer,
			buffer.buffer,
			0,
			bytemuck::bytes_of(climate),
		);
	}
	memory_barrier(dispatcher.context, dispatcher.command_buffer);
}
