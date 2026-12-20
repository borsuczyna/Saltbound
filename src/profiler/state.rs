//! The profiler's history: the scope trees, the per-frame series and the last frame of each kind.
//! Fed at the frame boundary (CPU) and when GPU timestamps come back (two frames late).

use super::cpu::{CpuSpan, ThreadSpan};
use super::ring::Ring;
use super::span::Span;
use super::tree::ScopeTree;

/// Frames kept for graphs and statistics (over 10 s even at 300 fps).
pub const HISTORY_FRAMES: usize = 4096;

/// Name of the CPU row holding the frame time no scope covers (event handling, the OS).
pub const OUTSIDE_SCOPES: &str = "(outside scopes)";

/// Whether and how GPU timestamps are measured.
#[derive(Clone, Debug, Default)]
pub enum GpuStatus {
	#[default]
	Unknown,
	Measuring { period_ns: f32, valid_bits: u32 },
	Unsupported(&'static str),
}

/// One value per frame for the frame graph.
pub struct FrameSeries {
	/// Wall time between frame boundaries.
	pub wall: Ring<f32>,
	/// Wall time minus the time blocked on the GPU or the display.
	pub busy: Ring<f32>,
	/// Fence, swapchain acquire and present waits.
	pub wait: Ring<f32>,
	/// First to last timestamp of the GPU frame.
	pub gpu: Ring<f32>,
	/// Audio synthesis time / audio time, per frame in which audio was rendered.
	pub audio_load: Ring<f32>,
}

impl FrameSeries {
	fn new() -> Self {
		Self {
			wall: Ring::new(HISTORY_FRAMES),
			busy: Ring::new(HISTORY_FRAMES),
			wait: Ring::new(HISTORY_FRAMES),
			gpu: Ring::new(HISTORY_FRAMES),
			audio_load: Ring::new(HISTORY_FRAMES),
		}
	}

	fn clear(&mut self) {
		for ring in [&mut self.wall, &mut self.busy, &mut self.wait, &mut self.gpu, &mut self.audio_load] {
			ring.clear();
		}
	}
}

pub struct ProfilerState {
	/// Scopes of the main thread.
	pub cpu: ScopeTree,
	/// Scopes of other threads, one root per thread.
	pub threads: ScopeTree,
	pub gpu: ScopeTree,
	pub series: FrameSeries,
	pub last_cpu_frame: Vec<Span>,
	pub last_cpu_frame_ms: f32,
	pub last_gpu_frame: Vec<Span>,
	pub last_gpu_frame_ms: f32,
	pub gpu_status: GpuStatus,
	pub paused: bool,
	/// Keep measuring while no profiler view is shown.
	pub background: bool,
	/// The F3 window.
	pub overlay: bool,
	/// Seconds the statistics average over.
	pub window_seconds: f32,
	/// Frame boundaries so far.
	pub frame_index: u64,
	/// SALTBOUND_PROFILE=1: always on, with a summary on stdout.
	forced: bool,
	viewed_frame: u64,
	last_boundary_ns: u64,
	active: bool,
	console_frames: u32,
	main_spans: Vec<CpuSpan>,
	thread_spans: Vec<ThreadSpan>,
}

impl ProfilerState {
	pub fn new() -> Self {
		Self {
			cpu: ScopeTree::new(HISTORY_FRAMES),
			threads: ScopeTree::new(HISTORY_FRAMES),
			gpu: ScopeTree::new(HISTORY_FRAMES),
			series: FrameSeries::new(),
			last_cpu_frame: Vec::new(),
			last_cpu_frame_ms: 0.0,
			last_gpu_frame: Vec::new(),
			last_gpu_frame_ms: 0.0,
			gpu_status: GpuStatus::Unknown,
			paused: false,
			background: false,
			overlay: false,
			window_seconds: 2.0,
			frame_index: 0,
			forced: std::env::var("SALTBOUND_PROFILE").map(|value| value != "0").unwrap_or(false),
			viewed_frame: 0,
			last_boundary_ns: 0,
			active: false,
			console_frames: 0,
			main_spans: Vec::new(),
			thread_spans: Vec::new(),
		}
	}

	/// Forgets every measurement (settings stay).
	pub fn reset(&mut self) {
		self.cpu.clear();
		self.threads.clear();
		self.gpu.clear();
		self.series.clear();
		self.last_cpu_frame.clear();
		self.last_gpu_frame.clear();
		self.last_cpu_frame_ms = 0.0;
		self.last_gpu_frame_ms = 0.0;
	}

	/// A profiler view was drawn this frame.
	pub fn mark_viewed(&mut self) {
		self.viewed_frame = self.frame_index;
	}

	pub fn is_forced(&self) -> bool {
		self.forced
	}

	/// Ends the frame that started at the previous boundary; returns whether the next one is measured.
	pub fn frame_boundary(&mut self, now_ns: u64) -> bool {
		super::cpu::take_main_spans(&mut self.main_spans);
		super::cpu::take_thread_spans(&mut self.thread_spans);
		let audio_load = super::load_meter::AUDIO_SYNTHESIS.take();
		if self.active && !self.paused && self.last_boundary_ns != 0 {
			self.add_cpu_frame(now_ns);
			if let Some(load) = audio_load {
				self.series.audio_load.push(load);
			}
			if self.forced {
				self.console_report();
			}
		}

		self.last_boundary_ns = now_ns;
		self.frame_index += 1;
		let viewed = self.frame_index.saturating_sub(self.viewed_frame) <= 2;
		let active = self.forced || self.background || self.overlay || viewed;
		if active && !self.active {
			// Measurements from before the pause in measuring would skew every average.
			self.reset();
		}
		self.active = active;
		active
	}

	fn add_cpu_frame(&mut self, now_ns: u64) {
		let frame_start = self.last_boundary_ns;
		let wall_ms = (now_ns.saturating_sub(frame_start)) as f64 * 1.0e-6;
		let (spans, wait_ms) = to_spans(&mut self.main_spans, frame_start);

		self.cpu.add_spans(None, &spans);
		let covered: f64 = spans.iter().filter(|span| span.depth == 0).map(|span| span.duration_ms).sum();
		self.cpu.add_value(None, OUTSIDE_SCOPES, (wall_ms - covered).max(0.0));
		self.cpu.end_frame();
		self.add_thread_frame();

		self.series.wall.push(wall_ms as f32);
		self.series.wait.push(wait_ms as f32);
		self.series.busy.push((wall_ms - wait_ms).max(0.0) as f32);
		self.last_cpu_frame = spans;
		self.last_cpu_frame_ms = wall_ms as f32;
	}

	/// Other threads: one root per thread with the time its outermost scopes took this frame.
	fn add_thread_frame(&mut self) {
		let mut spans = std::mem::take(&mut self.thread_spans);
		spans.sort_by(|a, b| a.thread.cmp(b.thread));
		for group in spans.chunk_by(|a, b| a.thread == b.thread) {
			let thread = group[0].thread;
			let mut cpu: Vec<CpuSpan> = group.iter().map(|entry| entry.span).collect();
			let first = cpu.iter().map(|span| span.start_ns).min().unwrap_or(0);
			let (converted, _) = to_spans(&mut cpu, first);
			let total: f64 = converted.iter().filter(|span| span.depth == 0).map(|span| span.duration_ms).sum();
			let root = self.threads.add_value(None, thread, total);
			self.threads.add_spans(Some(root), &converted);
		}
		self.threads.end_frame();
		self.thread_spans = spans;
		self.thread_spans.clear();
	}

	/// The GPU frame recorded a few frames ago: `spans` in pre-order, relative to its start.
	pub fn add_gpu_frame(&mut self, frame_ms: f64, spans: &[Span]) {
		if !self.active || self.paused {
			return;
		}
		self.gpu.add_frame(spans);
		self.series.gpu.push(frame_ms as f32);
		self.last_gpu_frame.clear();
		self.last_gpu_frame.extend_from_slice(spans);
		self.last_gpu_frame_ms = frame_ms as f32;
	}

	/// Frames in the newest `seconds` of wall time (at least 1 once anything was measured).
	pub fn frames_in(&self, seconds: f32) -> usize {
		let mut total = 0.0;
		let mut count = 0;
		for age in 0..self.series.wall.len() {
			total += self.series.wall.from_end(age).unwrap_or(0.0);
			count += 1;
			if total >= seconds * 1000.0 {
				break;
			}
		}
		count
	}

	/// SALTBOUND_PROFILE=1: a line of averages every 120 frames.
	fn console_report(&mut self) {
		self.console_frames += 1;
		if self.console_frames < 120 {
			return;
		}
		self.console_frames = 0;
		let average = |ring: &Ring<f32>| ring.latest(120).sum::<f32>() / ring.len().clamp(1, 120) as f32;
		let stages: Vec<String> = self
			.gpu
			.roots
			.iter()
			.map(|&root| format!("{} {:.2}", self.gpu.nodes[root].name, average(&self.gpu.nodes[root].history)))
			.collect();
		println!(
			"cpu {:.2} ms (busy {:.2}) | gpu {:.2} ms | {}",
			average(&self.series.wall),
			average(&self.series.busy),
			average(&self.series.gpu),
			stages.join(" | ")
		);
	}
}

/// Sorts scopes into pre-order and makes them relative to `origin_ns`. Also returns the time
/// spent in wait scopes (not counting waits nested in waits).
fn to_spans(cpu: &mut [CpuSpan], origin_ns: u64) -> (Vec<Span>, f64) {
	cpu.sort_by(|a, b| a.start_ns.cmp(&b.start_ns).then(a.depth.cmp(&b.depth)));
	let mut spans = Vec::with_capacity(cpu.len());
	let mut wait_ms = 0.0;
	let mut waiting_depth: Option<u8> = None;
	for span in cpu.iter() {
		if waiting_depth.is_some_and(|depth| span.depth <= depth) {
			waiting_depth = None;
		}
		let duration_ms = span.end_ns.saturating_sub(span.start_ns) as f64 * 1.0e-6;
		if span.wait && waiting_depth.is_none() {
			wait_ms += duration_ms;
			waiting_depth = Some(span.depth);
		}
		spans.push(Span {
			name: span.name,
			depth: span.depth,
			start_ms: span.start_ns.saturating_sub(origin_ns) as f64 * 1.0e-6,
			duration_ms,
			wait: span.wait,
		});
	}
	(spans, wait_ms)
}

#[cfg(test)]
mod tests {
	use super::to_spans;
	use crate::profiler::cpu::CpuSpan;

	fn cpu(name: &'static str, depth: u8, start_ms: u64, end_ms: u64, wait: bool) -> CpuSpan {
		CpuSpan { name, depth, start_ns: start_ms * 1_000_000, end_ns: end_ms * 1_000_000, wait }
	}

	#[test]
	fn post_order_scopes_become_pre_order() {
		// Guards finish inner scopes first.
		let mut finished = vec![cpu("inner", 1, 11, 12, false), cpu("outer", 0, 10, 15, false), cpu("next", 0, 15, 16, false)];
		let (spans, wait) = to_spans(&mut finished, 10_000_000);

		let names: Vec<&str> = spans.iter().map(|span| span.name).collect();
		assert_eq!(names, vec!["outer", "inner", "next"]);
		assert_eq!(spans[1].start_ms, 1.0);
		assert_eq!(spans[0].duration_ms, 5.0);
		assert_eq!(wait, 0.0);
	}

	#[test]
	fn nested_waits_count_once() {
		let mut finished = vec![cpu("present", 1, 2, 3, true), cpu("render", 0, 0, 6, true), cpu("fence", 0, 6, 8, true)];
		let (_, wait) = to_spans(&mut finished, 0);

		assert_eq!(wait, 8.0);
	}
}
