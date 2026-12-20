//! Parameters of the simulation core (binding 150, `shaders/common/sim_params.glsl`, std430),
//! written once per frame into the command buffer before the simulation passes.

use ash::vk;
use bytemuck::{Pod, Zeroable};

use super::dispatch::Dispatcher;
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::{Buffer, VulkanContext};

/// Most solver substeps per frame (swash Water.ts MAX_STEPS).
pub const MAX_WATER_STEPS: usize = 20;
/// Swell components (swash SWELL_COUNT).
pub const SWELL_COUNT: usize = 12;
/// Swell stage of the moment that is drawn.
pub const SWELL_DRAWN: usize = MAX_WATER_STEPS;
/// Most sand tool operations per frame (swash Tools.ts MAX_OPS).
pub const SAND_MAX_OPS: usize = 16;
/// Most moving bodies the sand settles around in one frame.
pub const SAND_MAX_MOVERS: usize = 64;

/// The water solver's parameters of one substep.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct WaterStep {
	/// dt, dx, time at the end of the substep, frame dt.
	pub a: [f32; 4],
	/// Sea level, gravity, Manning roughness, calm.
	pub b: [f32; 4],
	/// Rim width, rim rate, foam gain, foam life.
	pub c: [f32; 4],
	/// Drift reset bits, reset, drift cycle, seepage gain.
	pub d: [f32; 4],
}

/// The swell at one moment (swash SeaState) plus the big solitary wave.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SwellStage {
	/// kx, kz, omega, phase at this moment wrapped to [-pi, pi).
	pub wave: [[f32; 4]; SWELL_COUNT],
	/// Amplitude, velocity factor c / h, direction x, direction z.
	pub amp: [[f32; 4]; SWELL_COUNT],
	/// Travel direction xy, shelf depth, far depth.
	pub heading: [f32; 4],
	/// Solitary wave: crest position along the heading (m), height, half width (m), celerity.
	pub big: [f32; 4],
}

/// Sand parameters (swash SandParams), see `SandStep` in `sim_params.glsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct SandStep {
	/// Domain (m), cells per side, dx (m), dt (s).
	pub a: [f32; 4],
	/// Sea level, film time (s), transport, levelling.
	pub b: [f32; 4],
	/// Scour, recovery (s), pace, reach (m).
	pub c: [f32; 4],
	/// Wake (m), frame, wake all tiles, settle.
	pub d: [f32; 4],
	/// Bodies, movers, tool operations, unused.
	pub e: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SimParams {
	pub water: [WaterStep; MAX_WATER_STEPS],
	pub swell: [SwellStage; MAX_WATER_STEPS + 1],
	pub sand: SandStep,
	pub tools: [[f32; 4]; SAND_MAX_OPS * 3],
	pub movers: [[f32; 4]; SAND_MAX_MOVERS],
	pub motions: [[f32; 4]; SAND_MAX_MOVERS],
}

// vkCmdUpdateBuffer takes at most 65536 bytes.
const _: () = assert!(std::mem::size_of::<SimParams>() <= 65536);

pub fn create_params_buffer(context: &VulkanContext) -> Buffer {
	Buffer::device_local(
		context,
		std::mem::size_of::<SimParams>() as vk::DeviceSize,
		vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
	)
}

/// Records this frame's parameters, followed by a barrier for the passes that read them.
pub fn record_params(dispatcher: &Dispatcher, buffer: &Buffer, params: &SimParams) {
	memory_barrier(dispatcher.context, dispatcher.command_buffer);
	unsafe {
		dispatcher.context.device.cmd_update_buffer(dispatcher.command_buffer, buffer.buffer, 0, bytemuck::bytes_of(params));
	}
	memory_barrier(dispatcher.context, dispatcher.command_buffer);
}

/// Bits of a u32 carried in a float push constant or parameter slot.
pub fn bits(value: u32) -> f32 {
	f32::from_bits(value)
}
