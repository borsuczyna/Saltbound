//! Frame time graph: CPU frame, CPU busy, waits and GPU frame over the last seconds, with the
//! 60 and 30 fps lines and a readout under the mouse.

use imgui::Ui;

use super::palette;
use crate::profiler::ring::Ring;
use crate::profiler::state::FrameSeries;

struct Series<'a> {
	label: &'static str,
	ring: &'a Ring<f32>,
	color: [f32; 4],
}

/// Draws the graph over the full available width.
pub fn draw(ui: &Ui, series: &FrameSeries, frames: usize, height: f32) {
	let lines = [
		Series { label: "CPU frame", ring: &series.wall, color: palette::CPU_FRAME },
		Series { label: "CPU busy", ring: &series.busy, color: palette::CPU_BUSY },
		Series { label: "Waits", ring: &series.wait, color: palette::WAIT },
		Series { label: "GPU frame", ring: &series.gpu, color: palette::GPU_FRAME },
	];

	let origin = ui.cursor_screen_pos();
	let width = ui.content_region_avail()[0].max(50.0);
	let end = [origin[0] + width, origin[1] + height];
	ui.invisible_button("##frame_graph", [width, height]);
	let hovered = ui.is_item_hovered();

	let count = frames.clamp(2, series.wall.capacity());
	let peak = lines.iter().flat_map(|line| line.ring.latest(count)).fold(0.0f32, f32::max);
	let scale = graph_scale(peak);
	let x_of = |index: usize| origin[0] + width * index as f32 / (count - 1) as f32;
	let y_of = |ms: f32| end[1] - (ms / scale).clamp(0.0, 1.0) * (height - 2.0) - 1.0;

	let draw = ui.get_window_draw_list();
	draw.add_rect(origin, end, palette::GRAPH_BACKGROUND).filled(true).rounding(3.0).build();
	for (ms, label) in [(1000.0 / 60.0, "16.7 ms  60 fps"), (1000.0 / 30.0, "33.3 ms  30 fps")] {
		if ms < scale {
			let y = y_of(ms);
			draw.add_line([origin[0], y], [end[0], y], palette::GUIDE).thickness(1.0).build();
			draw.add_text([origin[0] + 4.0, y - ui.text_line_height() - 1.0], palette::GUIDE_TEXT, label);
		}
	}
	draw.add_text([end[0] - ui.calc_text_size(format!("{scale:.0} ms"))[0] - 4.0, origin[1] + 2.0], palette::GUIDE_TEXT, format!("{scale:.0} ms"));

	for line in &lines {
		let values: Vec<f32> = line.ring.latest(count).collect();
		if values.len() < 2 {
			continue;
		}
		// Newest at the right edge; a shorter series (the GPU lags) still ends there.
		let shift = count - values.len();
		let points: Vec<[f32; 2]> = values.iter().enumerate().map(|(index, &ms)| [x_of(index + shift), y_of(ms)]).collect();
		draw.add_polyline(points, line.color).thickness(1.4).build();
	}

	if hovered {
		let mouse = ui.io().mouse_pos;
		let index = (((mouse[0] - origin[0]) / width) * (count - 1) as f32).round().clamp(0.0, (count - 1) as f32) as usize;
		let age = count - 1 - index;
		draw.add_line([x_of(index), origin[1]], [x_of(index), end[1]], palette::GUIDE_TEXT).thickness(1.0).build();
		ui.tooltip(|| {
			ui.text(format!("{age} frames ago"));
			for line in &lines {
				if let Some(ms) = line.ring.from_end(age) {
					ui.text_colored(line.color, format!("{:<10} {ms:7.2} ms", line.label));
				}
			}
		});
	}

	for (index, line) in lines.iter().enumerate() {
		if index > 0 {
			ui.same_line();
		}
		ui.text_colored(line.color, format!("- {}", line.label));
	}
}

/// Vertical range: 20 ms when everything fits, 40 ms up to 30 fps, then steps of 25 ms.
fn graph_scale(peak: f32) -> f32 {
	if peak <= 18.0 {
		20.0
	} else if peak <= 36.0 {
		40.0
	} else {
		((peak * 1.1 / 25.0).ceil() * 25.0).min(500.0)
	}
}
