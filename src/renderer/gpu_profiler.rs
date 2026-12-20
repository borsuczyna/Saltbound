//! GPU timestamp profiler: measures the duration of each recorded frame stage.
//! Enabled with the environment variable SALTBOUND_PROFILE=1; prints averages to stdout.

use ash::vk;

use super::frame_sync::FRAMES_IN_FLIGHT;
use crate::vulkan::VulkanContext;

const MAX_MARKS: u32 = 24;
const REPORT_INTERVAL: u32 = 120;

pub struct GpuProfiler {
	enabled: bool,
	pool: vk::QueryPool,
	timestamp_period_ms: f64,
	labels: [Vec<&'static str>; FRAMES_IN_FLIGHT],
	written: [bool; FRAMES_IN_FLIGHT],
	totals: Vec<(&'static str, f64)>,
	frames_accumulated: u32,
}

impl GpuProfiler {
	pub fn new(context: &VulkanContext) -> Self {
		let enabled = std::env::var("SALTBOUND_PROFILE").map(|value| value != "0").unwrap_or(false);
		let pool = if enabled {
			let info = vk::QueryPoolCreateInfo::default()
				.query_type(vk::QueryType::TIMESTAMP)
				.query_count(MAX_MARKS * FRAMES_IN_FLIGHT as u32);
			unsafe { context.device.create_query_pool(&info, None).unwrap() }
		} else {
			vk::QueryPool::null()
		};

		Self {
			enabled,
			pool,
			timestamp_period_ms: context.timestamp_period_ns as f64 * 1.0e-6,
			labels: std::array::from_fn(|_| Vec::new()),
			written: [false; FRAMES_IN_FLIGHT],
			totals: Vec::new(),
			frames_accumulated: 0,
		}
	}

	/// Reads the finished timestamps of `slot` (its fence has been waited on), then resets it.
	pub fn begin_frame(&mut self, context: &VulkanContext, command_buffer: vk::CommandBuffer, slot: usize) {
		if !self.enabled {
			return;
		}
		if self.written[slot] {
			self.collect(context, slot);
		}

		let first = slot as u32 * MAX_MARKS;
		unsafe { context.device.cmd_reset_query_pool(command_buffer, self.pool, first, MAX_MARKS) };
		self.labels[slot].clear();
		self.written[slot] = true;
		self.mark(context, command_buffer, slot, "start");
	}

	/// Writes a timestamp after all previously recorded work; `label` names the stage that just ended.
	pub fn mark(&mut self, context: &VulkanContext, command_buffer: vk::CommandBuffer, slot: usize, label: &'static str) {
		if !self.enabled || self.labels[slot].len() as u32 >= MAX_MARKS {
			return;
		}
		let query = slot as u32 * MAX_MARKS + self.labels[slot].len() as u32;
		unsafe {
			context.device.cmd_write_timestamp2(
				command_buffer,
				vk::PipelineStageFlags2::ALL_COMMANDS,
				self.pool,
				query,
			);
		}
		self.labels[slot].push(label);
	}

	fn collect(&mut self, context: &VulkanContext, slot: usize) {
		let count = self.labels[slot].len();
		if count < 2 {
			return;
		}

		let mut stamps = vec![0u64; count];
		let result = unsafe {
			context.device.get_query_pool_results(
				self.pool,
				slot as u32 * MAX_MARKS,
				&mut stamps,
				vk::QueryResultFlags::TYPE_64,
			)
		};
		if result.is_err() {
			return;
		}

		if self.totals.len() != count - 1 {
			self.totals = self.labels[slot][1..].iter().map(|&label| (label, 0.0)).collect();
			self.frames_accumulated = 0;
		}
		for index in 1..count {
			let milliseconds = (stamps[index] - stamps[index - 1]) as f64 * self.timestamp_period_ms;
			self.totals[index - 1].1 += milliseconds;
		}
		self.frames_accumulated += 1;

		if self.frames_accumulated >= REPORT_INTERVAL {
			self.report();
		}
	}

	fn report(&mut self) {
		let frames = self.frames_accumulated as f64;
		let total: f64 = self.totals.iter().map(|(_, sum)| sum).sum::<f64>() / frames;
		let stages: Vec<String> = self
			.totals
			.iter()
			.map(|(label, sum)| format!("{label} {:.2}", sum / frames))
			.collect();
		println!("gpu {total:.2} ms | {}", stages.join(" | "));

		for entry in &mut self.totals {
			entry.1 = 0.0;
		}
		self.frames_accumulated = 0;
	}

	pub fn destroy(&self, context: &VulkanContext) {
		if self.enabled {
			unsafe { context.device.destroy_query_pool(self.pool, None) };
		}
	}
}
