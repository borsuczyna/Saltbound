//! Statistics over the averaging window, computed from the history for the tables and exports.

use super::span::Span;
use super::state::{GpuStatus, ProfilerState};
use super::stats::Summary;
use super::tree::ScopeTree;

/// Samples in the small per-row history graph.
pub const SPARK_SAMPLES: usize = 120;

/// One scope over the window.
pub struct Row {
	pub name: &'static str,
	pub path: String,
	pub depth: u8,
	pub children: Vec<usize>,
	pub wait: bool,
	pub summary: Summary,
	/// Calls per frame, averaged.
	pub calls: f32,
	/// Average share of the frame (CPU wall time or GPU frame time), percent.
	pub percent: f32,
	pub spark: Vec<f32>,
}

/// A scope tree over the window; `rows` are indexed like the tree's nodes.
#[derive(Default)]
pub struct TreeReport {
	pub rows: Vec<Row>,
	pub roots: Vec<usize>,
}

pub struct Report {
	pub frames: usize,
	pub wall: Summary,
	pub busy: Summary,
	pub wait: Summary,
	pub gpu: Summary,
	pub audio_load: Option<Summary>,
	pub cpu: TreeReport,
	pub threads: TreeReport,
	pub gpu_tree: TreeReport,
	pub gpu_status: GpuStatus,
	pub last_gpu_frame: Vec<Span>,
	pub last_gpu_frame_ms: f32,
	pub last_cpu_frame: Vec<Span>,
	pub last_cpu_frame_ms: f32,
}

impl Report {
	pub fn build(state: &ProfilerState) -> Self {
		let frames = state.frames_in(state.window_seconds).max(1);
		let mut samples = Vec::new();
		let mut scratch = Vec::new();
		let mut summarise = |ring: &super::ring::Ring<f32>| {
			ring.copy_latest(frames, &mut samples);
			Summary::of(&samples, &mut scratch)
		};
		let series = &state.series;
		let wall = summarise(&series.wall);
		let busy = summarise(&series.busy);
		let wait = summarise(&series.wait);
		let gpu = summarise(&series.gpu);
		let audio_load = (!series.audio_load.is_empty()).then(|| summarise(&series.audio_load));

		Self {
			frames,
			wall,
			busy,
			wait,
			gpu,
			audio_load,
			cpu: tree_report(&state.cpu, frames, wall.avg),
			threads: tree_report(&state.threads, frames, wall.avg),
			gpu_tree: tree_report(&state.gpu, frames, gpu.avg),
			gpu_status: state.gpu_status.clone(),
			last_gpu_frame: state.last_gpu_frame.clone(),
			last_gpu_frame_ms: state.last_gpu_frame_ms,
			last_cpu_frame: state.last_cpu_frame.clone(),
			last_cpu_frame_ms: state.last_cpu_frame_ms,
		}
	}
}

fn tree_report(tree: &ScopeTree, frames: usize, frame_ms: f32) -> TreeReport {
	let mut samples = Vec::with_capacity(frames);
	let mut scratch = Vec::with_capacity(frames);
	let rows = tree
		.nodes
		.iter()
		.enumerate()
		.map(|(index, node)| {
			node.history.copy_latest(frames, &mut samples);
			let summary = Summary::of(&samples, &mut scratch);
			let calls = node.calls.latest(frames).map(f32::from).sum::<f32>() / samples.len().max(1) as f32;
			Row {
				name: node.name,
				path: tree.path(index),
				depth: node.depth,
				children: node.children.clone(),
				wait: node.wait,
				summary,
				calls,
				percent: if frame_ms > 0.0 { 100.0 * summary.avg / frame_ms } else { 0.0 },
				spark: node.history.latest(SPARK_SAMPLES).collect(),
			}
		})
		.collect();
	TreeReport { rows, roots: tree.roots.clone() }
}

impl TreeReport {
	/// Node indices in display order (depth first, children in tree order).
	pub fn ordered(&self) -> Vec<usize> {
		let mut order = Vec::with_capacity(self.rows.len());
		let mut stack: Vec<usize> = self.roots.iter().rev().copied().collect();
		while let Some(index) = stack.pop() {
			order.push(index);
			stack.extend(self.rows[index].children.iter().rev().copied());
		}
		order
	}
}
