//! GPU scopes from anywhere a frame is recorded: the frame being recorded lives in a thread-local
//! between `GpuProfiler::begin_frame` and `end_frame`, so passes need no profiler argument.
//!
//! ```ignore
//! let _gpu = dispatcher.gpu_scope("flora");   // until the end of the block
//! dispatcher.gpu_timed("ocean", || ocean.record(&dispatcher, variant, dt));
//! dispatcher.gpu_mark("cull");                // the work since the previous boundary
//! dispatcher.gpu_mark("sand/evolve");         // ... grouped under "sand"
//! ```

use std::cell::RefCell;

use ash::vk;

use super::recorder::ScopeRecorder;
use crate::sim::dispatch::Dispatcher;
use crate::vulkan::VulkanContext;

pub(super) struct ActiveFrame {
	pub command_buffer: vk::CommandBuffer,
	pub pool: vk::QueryPool,
	pub recorder: ScopeRecorder,
}

thread_local! {
	static ACTIVE_FRAME: RefCell<Option<ActiveFrame>> = const { RefCell::new(None) };
}

pub(super) fn install(frame: ActiveFrame) {
	ACTIVE_FRAME.with(|active| *active.borrow_mut() = Some(frame));
}

pub(super) fn take() -> Option<ActiveFrame> {
	ACTIVE_FRAME.with(|active| active.borrow_mut().take())
}

/// Runs `step` on the frame being recorded into `command_buffer` and writes the timestamp it asks for.
pub(super) fn record(context: &VulkanContext, command_buffer: vk::CommandBuffer, step: impl FnOnce(&mut ScopeRecorder) -> Option<u32>) {
	let target = ACTIVE_FRAME.with(|active| {
		let mut active = active.borrow_mut();
		let frame = active.as_mut().filter(|frame| frame.command_buffer == command_buffer)?;
		step(&mut frame.recorder).map(|query| (frame.pool, query))
	});
	if let Some((pool, query)) = target {
		write_timestamp(context, command_buffer, pool, query);
	}
}

pub(super) fn write_timestamp(context: &VulkanContext, command_buffer: vk::CommandBuffer, pool: vk::QueryPool, query: u32) {
	unsafe {
		context.device.cmd_write_timestamp2(command_buffer, vk::PipelineStageFlags2::ALL_COMMANDS, pool, query);
	}
}

/// Opens a GPU scope that closes when dropped.
pub fn begin_scope<'a>(context: &'a VulkanContext, command_buffer: vk::CommandBuffer, name: &'static str) -> GpuScope<'a> {
	record(context, command_buffer, |recorder| recorder.begin(name));
	GpuScope { context, command_buffer }
}

/// Ends a stage that began at the previous boundary ("group/name" nests it in "group").
pub fn mark(context: &VulkanContext, command_buffer: vk::CommandBuffer, name: &'static str) {
	record(context, command_buffer, |recorder| recorder.mark(name));
}

#[must_use = "the GPU scope ends when this guard is dropped"]
pub struct GpuScope<'a> {
	context: &'a VulkanContext,
	command_buffer: vk::CommandBuffer,
}

impl Drop for GpuScope<'_> {
	fn drop(&mut self) {
		record(self.context, self.command_buffer, |recorder| recorder.end());
	}
}

impl<'a> Dispatcher<'a> {
	/// GPU timing of the work recorded until the returned guard is dropped.
	pub fn gpu_scope(&self, name: &'static str) -> GpuScope<'a> {
		begin_scope(self.context, self.command_buffer, name)
	}

	/// GPU timing of the work `work` records: `dispatcher.gpu_timed("ocean", || ocean.record(..))`.
	pub fn gpu_timed<R>(&self, name: &'static str, work: impl FnOnce() -> R) -> R {
		let _scope = self.gpu_scope(name);
		work()
	}

	/// GPU timing of the work recorded since the previous scope boundary.
	pub fn gpu_mark(&self, name: &'static str) {
		mark(self.context, self.command_buffer, name);
	}
}
