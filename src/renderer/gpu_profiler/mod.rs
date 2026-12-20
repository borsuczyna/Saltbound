//! GPU timestamp profiler: hierarchical scopes around every pass, read back without stalling.
//!
//! Each frame in flight has its own query pool. A slot's timestamps are read when the slot comes
//! round again, after its fence was waited on (FRAMES_IN_FLIGHT frames later), so the read never
//! waits. Timestamps are masked to the queue's `timestampValidBits` and converted with
//! `timestampPeriod`; a queue without timestamps turns the GPU side off.

mod memory_budget;
mod recorder;
mod scope;

use ash::vk;

use super::frame_sync::FRAMES_IN_FLIGHT;
use crate::profiler::GpuStatus;
use crate::vulkan::VulkanContext;
use memory_budget::MemoryBudget;
use recorder::{resolve, PendingScope, ScopeRecorder};
use scope::ActiveFrame;

#[allow(unused_imports)]
pub use scope::{begin_scope, mark, GpuScope};

/// Timestamps per frame (a scope takes two, a mark one).
const QUERIES_PER_FRAME: u32 = 512;
/// Frames between two reads of the memory heaps.
const MEMORY_INTERVAL: u32 = 30;

struct RecordedFrame {
	scopes: Vec<PendingScope>,
	used: u32,
}

pub struct GpuProfiler {
	supported: bool,
	period_ns: f64,
	valid_bits: u32,
	pools: Vec<vk::QueryPool>,
	recorded: Vec<Option<RecordedFrame>>,
	stamps: Vec<u64>,
	memory: MemoryBudget,
	frames_since_memory: u32,
}

impl GpuProfiler {
	pub fn new(context: &VulkanContext) -> Self {
		let families = unsafe { context.instance.get_physical_device_queue_family_properties(context.physical_device) };
		let valid_bits = families.get(context.queue_family as usize).map_or(0, |family| family.timestamp_valid_bits);
		let period_ns = context.timestamp_period_ns as f64;
		let supported = valid_bits > 0 && period_ns > 0.0;
		crate::profiler::set_gpu_status(if supported {
			GpuStatus::Measuring { period_ns: period_ns as f32, valid_bits }
		} else {
			GpuStatus::Unsupported("the graphics queue has no timestamps (timestampValidBits = 0)")
		});

		let pools = if supported {
			let info = vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(QUERIES_PER_FRAME);
			(0..FRAMES_IN_FLIGHT).map(|_| unsafe { context.device.create_query_pool(&info, None).unwrap() }).collect()
		} else {
			Vec::new()
		};

		let memory = MemoryBudget::new(context);
		crate::profiler::memory::set_heaps(memory.read(context));
		Self {
			supported,
			period_ns,
			valid_bits,
			pools,
			recorded: (0..FRAMES_IN_FLIGHT).map(|_| None).collect(),
			stamps: vec![0; QUERIES_PER_FRAME as usize],
			memory,
			frames_since_memory: 0,
		}
	}

	/// Reads `slot`'s previous frame (its fence has been waited on), then starts measuring this one.
	pub fn begin_frame(&mut self, context: &VulkanContext, command_buffer: vk::CommandBuffer, slot: usize) {
		self.collect(context, slot);
		if !crate::profiler::is_active() {
			return;
		}

		self.frames_since_memory += 1;
		if self.frames_since_memory >= MEMORY_INTERVAL {
			self.frames_since_memory = 0;
			crate::profiler::memory::set_heaps(self.memory.read(context));
		}
		if !self.supported {
			return;
		}

		let pool = self.pools[slot];
		unsafe { context.device.cmd_reset_query_pool(command_buffer, pool, 0, QUERIES_PER_FRAME) };
		let mut recorder = ScopeRecorder::new(QUERIES_PER_FRAME);
		if let Some(query) = recorder.begin("frame") {
			scope::write_timestamp(context, command_buffer, pool, query);
		}
		scope::install(ActiveFrame { command_buffer, pool, recorder });
	}

	/// Closes the frame's scopes; call last, before the command buffer ends.
	pub fn end_frame(&mut self, context: &VulkanContext, command_buffer: vk::CommandBuffer, slot: usize) {
		let Some(mut frame) = scope::take() else { return };
		if let Some(query) = frame.recorder.finish() {
			scope::write_timestamp(context, command_buffer, frame.pool, query);
		}
		let used = frame.recorder.used();
		self.recorded[slot] = Some(RecordedFrame { scopes: frame.recorder.into_scopes(), used });
	}

	/// Ends a stage that began at the previous boundary. Kept for code that records passes with
	/// `self.profiler.mark(context, command_buffer, slot, "name")`; prefer `dispatcher.gpu_timed`.
	#[allow(dead_code)]
	pub fn mark(&mut self, context: &VulkanContext, command_buffer: vk::CommandBuffer, _slot: usize, label: &'static str) {
		scope::mark(context, command_buffer, label);
	}

	fn collect(&mut self, context: &VulkanContext, slot: usize) {
		let Some(frame) = self.recorded[slot].take() else { return };
		let stamps = &mut self.stamps[..frame.used as usize];
		let result = unsafe {
			context.device.get_query_pool_results(self.pools[slot], 0, stamps, vk::QueryResultFlags::TYPE_64)
		};
		if result.is_err() {
			return;
		}
		if let Some((frame_ms, spans)) = resolve(&frame.scopes, stamps, self.period_ns, self.valid_bits) {
			crate::profiler::add_gpu_frame(frame_ms, &spans);
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for &pool in &self.pools {
			unsafe { context.device.destroy_query_pool(pool, None) };
		}
	}
}
