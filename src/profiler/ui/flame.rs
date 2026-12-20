//! The last frame's scopes laid out in time: one bar per scope, one row per nesting level.

use imgui::Ui;

use super::palette;
use crate::profiler::Span;

/// Draws `spans` (relative to a frame of `total_ms`) over the full available width.
pub fn draw(ui: &Ui, id: &str, spans: &[Span], total_ms: f32) {
	let rows = spans.iter().map(|span| span.depth as usize + 1).max().unwrap_or(1);
	let row_height = ui.text_line_height() + 6.0;
	let origin = ui.cursor_screen_pos();
	let width = ui.content_region_avail()[0].max(50.0);
	let height = rows as f32 * row_height;
	ui.invisible_button(id, [width, height]);
	let hovered = ui.is_item_hovered();

	let draw = ui.get_window_draw_list();
	draw.add_rect(origin, [origin[0] + width, origin[1] + height], palette::GRAPH_BACKGROUND).filled(true).rounding(3.0).build();
	if total_ms <= 0.0 || spans.is_empty() {
		draw.add_text([origin[0] + 6.0, origin[1] + 3.0], palette::GUIDE_TEXT, "no frame measured yet");
		return;
	}

	let scale = width / total_ms;
	let mouse = ui.io().mouse_pos;
	let mut under_mouse: Option<&Span> = None;
	for span in spans {
		let left = origin[0] + span.start_ms as f32 * scale;
		let right = (left + span.duration_ms as f32 * scale).max(left + 1.0).min(origin[0] + width);
		let top = origin[1] + span.depth as f32 * row_height;
		let bottom = top + row_height - 1.0;
		let color = if span.wait { palette::WAIT } else { palette::of_name(span.name) };
		draw.add_rect([left, top], [right, bottom], color).filled(true).rounding(2.0).build();

		let label_width = ui.calc_text_size(span.name)[0];
		if right - left > label_width + 6.0 {
			draw.add_text([left + 3.0, top + 3.0], palette::BAR_TEXT, span.name);
		}
		if hovered && mouse[0] >= left && mouse[0] < right && mouse[1] >= top && mouse[1] < bottom {
			under_mouse = Some(span);
		}
	}

	if let Some(span) = under_mouse {
		ui.tooltip(|| {
			ui.text(span.name);
			ui.text(format!("{:.3} ms  ({:.1} % of the frame)", span.duration_ms, 100.0 * span.duration_ms as f32 / total_ms));
			ui.text_disabled(format!("starts at {:.3} ms", span.start_ms));
		});
	}
}
