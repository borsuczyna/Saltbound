//! The profiler page of the Tab panel and the F3 window (same contents).

mod flame;
mod frame_graph;
mod memory_view;
mod palette;
mod scope_table;

use std::time::{Duration, Instant};

use imgui::{Condition, TreeNodeFlags, Ui};

use super::export;
use super::memory::{self, GroupUsage, HeapBudget};
use super::report::Report;
use super::state::{GpuStatus, ProfilerState};
use scope_table::SortSpec;

/// The tables are recomputed this often (readable numbers, a cheap UI).
const REFRESH: Duration = Duration::from_millis(250);
/// Seconds of history in the frame graph.
const GRAPH_SECONDS: f32 = 10.0;

#[derive(Default)]
pub struct ProfilerView {
	report: Option<Report>,
	refreshed: Option<Instant>,
	heaps: Vec<HeapBudget>,
	groups: Vec<GroupUsage>,
	gpu_sort: SortSpec,
	cpu_sort: SortSpec,
	thread_sort: SortSpec,
	message: String,
}

impl ProfilerView {
	/// Everything: toolbar, frame graph, last frames, scope tables and memory.
	pub fn draw(&mut self, ui: &Ui) {
		let line = ui.text_line_height_with_spacing();
		super::with_state(|state| {
			state.mark_viewed();
			self.toolbar(ui, state);
			let stale = self.refreshed.map_or(true, |time| time.elapsed() >= REFRESH);
			if stale || self.report.is_none() {
				self.refresh(state);
			}
			ui.separator();
			if let Some(report) = &self.report {
				summary(ui, report);
			}
			let graph_frames = state.frames_in(GRAPH_SECONDS);
			frame_graph::draw(ui, &state.series, graph_frames, line * 7.0);
		});

		let Some(report) = &self.report else { return };
		match &report.gpu_status {
			GpuStatus::Unsupported(reason) => ui.text_colored([1.0, 0.6, 0.4, 1.0], format!("GPU timings off: {reason}")),
			GpuStatus::Measuring { period_ns, valid_bits } => {
				ui.text_disabled(format!("GPU timestamps: {period_ns:.2} ns per tick, {valid_bits} valid bits, read {} frames late", crate::renderer::frame_sync::FRAMES_IN_FLIGHT));
			}
			GpuStatus::Unknown => {}
		}
		if ui.collapsing_header("Last GPU frame", TreeNodeFlags::DEFAULT_OPEN) {
			flame::draw(ui, "##gpu_flame", &report.last_gpu_frame, report.last_gpu_frame_ms);
		}
		if ui.collapsing_header("Last CPU frame (main thread)", TreeNodeFlags::empty()) {
			flame::draw(ui, "##cpu_flame", &report.last_cpu_frame, report.last_cpu_frame_ms);
		}
		if ui.collapsing_header("GPU passes", TreeNodeFlags::DEFAULT_OPEN) {
			scope_table::draw(ui, "##gpu_scopes", &report.gpu_tree, &mut self.gpu_sort, line * 18.0);
		}
		if ui.collapsing_header("CPU scopes (main thread)", TreeNodeFlags::DEFAULT_OPEN) {
			scope_table::draw(ui, "##cpu_scopes", &report.cpu, &mut self.cpu_sort, line * 16.0);
		}
		if ui.collapsing_header("Other threads", TreeNodeFlags::empty()) {
			if let Some(load) = &report.audio_load {
				ui.text(format!(
					"Audio synthesis: {:.1} % of real time on average, {:.1} % at worst (100 % = falls behind)",
					load.avg * 100.0,
					load.max * 100.0
				));
			}
			scope_table::draw(ui, "##thread_scopes", &report.threads, &mut self.thread_sort, line * 8.0);
		}
		if ui.collapsing_header("GPU memory", TreeNodeFlags::empty()) {
			memory_view::draw(ui, &self.heaps, &self.groups);
		}
	}

	/// The F3 window. Without `interactive` (the game has the mouse) it only shows.
	pub fn draw_window(&mut self, ui: &Ui, display: [f32; 2], scale: f32, interactive: bool) {
		let width = (760.0 * scale).min(display[0] - 24.0).max(200.0);
		let height = (display[1] - 24.0).max(200.0);
		let mut window = ui
			.window("Profiler  (F3)")
			.position([display[0] - width - 12.0, 12.0], Condition::FirstUseEver)
			.size([width, height], Condition::FirstUseEver)
			.bg_alpha(0.9)
			.focus_on_appearing(false)
			.collapsible(true);
		if !interactive {
			window = window.no_inputs();
		}
		window.build(|| self.draw(ui));
	}

	fn refresh(&mut self, state: &ProfilerState) {
		self.report = Some(Report::build(state));
		self.heaps = memory::heaps();
		self.groups = memory::groups();
		self.refreshed = Some(Instant::now());
	}

	fn toolbar(&mut self, ui: &Ui, state: &mut ProfilerState) {
		if ui.button(if state.paused { "Resume" } else { "Pause" }) {
			state.paused = !state.paused;
		}
		ui.same_line();
		if ui.button("Reset") {
			state.reset();
			self.refresh(state);
		}
		ui.same_line();
		if ui.button("Copy as text") {
			ui.set_clipboard_text(export::to_text(&Report::build(state)));
			self.message = "Copied to the clipboard.".into();
		}
		ui.same_line();
		if ui.button("Save CSV") {
			self.message = saved(export::save("csv", &export::to_csv(&Report::build(state))));
		}
		ui.same_line();
		if ui.button("Save JSON") {
			let json = export::to_json(&Report::build(state), &memory::heaps(), &memory::groups());
			self.message = saved(export::save("json", &json));
		}

		let width = ui.push_item_width(ui.calc_text_size("0000000000000")[0]);
		ui.slider_config("Average over (s)", 0.25, 10.0).display_format("%.2f").build(&mut state.window_seconds);
		width.end();
		ui.same_line();
		ui.checkbox("Capture in background", &mut state.background);
		ui.same_line();
		ui.checkbox("F3 window", &mut state.overlay);
		if state.paused {
			ui.text_colored([0.98, 0.78, 0.36, 1.0], "Paused: the numbers are frozen.");
		} else if !self.message.is_empty() {
			ui.text_disabled(&self.message);
		}
	}
}

fn saved(result: std::io::Result<String>) -> String {
	match result {
		Ok(name) => format!("Saved {name} in the working directory."),
		Err(error) => format!("Could not save: {error}"),
	}
}

fn summary(ui: &Ui, report: &Report) {
	let fps = if report.wall.avg > 0.0 { 1000.0 / report.wall.avg } else { 0.0 };
	ui.text_colored(
		palette::HEADING,
		format!("{fps:.0} fps over {} frames   (min / avg / max / p99 ms)", report.frames),
	);
	let rows = [
		("CPU frame", &report.wall, palette::CPU_FRAME),
		("CPU busy", &report.busy, palette::CPU_BUSY),
		("Waits", &report.wait, palette::WAIT),
		("GPU frame", &report.gpu, palette::GPU_FRAME),
	];
	let second_column = ui.cursor_pos()[0] + ui.content_region_avail()[0] * 0.5;
	for (index, (name, stats, color)) in rows.into_iter().enumerate() {
		if index % 2 == 1 {
			ui.same_line_with_pos(second_column);
		}
		ui.text_colored(color, format!("{name:<10} {:6.2} {:6.2} {:6.2} {:6.2}", stats.min, stats.avg, stats.max, stats.p99));
	}
}
