//! Sortable tree table of scopes: average, maximum and 99th percentile milliseconds, share of the
//! frame, calls per frame and a small history graph per row. Children are sorted within their parent.

use imgui::{TableColumnFlags, TableColumnSetup, TableFlags, TableSortDirection, TreeNodeFlags, Ui};

use super::palette;
use crate::profiler::report::{Row, TreeReport};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
	/// Recording order (the order passes run in).
	Order,
	Name,
	Average,
	Maximum,
	Percentile,
	Calls,
}

#[derive(Clone, Copy)]
pub struct SortSpec {
	pub key: SortKey,
	pub descending: bool,
}

impl Default for SortSpec {
	fn default() -> Self {
		Self { key: SortKey::Order, descending: false }
	}
}

const COLUMNS: [(&str, SortKey); 7] = [
	("Scope", SortKey::Name),
	("Avg ms", SortKey::Average),
	("Max ms", SortKey::Maximum),
	("P99 ms", SortKey::Percentile),
	("% frame", SortKey::Average),
	("Calls", SortKey::Calls),
	("History", SortKey::Order),
];

/// Draws `tree` as a table of at most `height` pixels (scrolls beyond).
pub fn draw(ui: &Ui, id: &str, tree: &TreeReport, sort: &mut SortSpec, height: f32) {
	if tree.rows.is_empty() {
		ui.text_disabled("Nothing measured yet.");
		return;
	}

	let flags = TableFlags::SORTABLE
		| TableFlags::SORT_TRISTATE
		| TableFlags::RESIZABLE
		| TableFlags::ROW_BG
		| TableFlags::BORDERS_OUTER
		| TableFlags::BORDERS_INNER_V
		| TableFlags::SCROLL_Y
		| TableFlags::SIZING_FIXED_FIT;
	let Some(_table) = ui.begin_table_with_sizing(id, COLUMNS.len(), flags, [0.0, height], 0.0) else { return };
	let number = ui.calc_text_size("0000.000")[0];
	for (index, (name, _)) in COLUMNS.iter().enumerate() {
		let mut setup = TableColumnSetup::new(*name);
		setup.flags = match index {
			0 => TableColumnFlags::WIDTH_STRETCH | TableColumnFlags::NO_HIDE,
			6 => TableColumnFlags::WIDTH_FIXED | TableColumnFlags::NO_SORT,
			_ => TableColumnFlags::WIDTH_FIXED | TableColumnFlags::PREFER_SORT_DESCENDING,
		};
		setup.init_width_or_weight = match index {
			0 => 1.0,
			6 => number * 1.6,
			_ => number,
		};
		ui.table_setup_column_with(setup);
	}
	ui.table_setup_scroll_freeze(0, 1);
	ui.table_headers_row();
	read_sort(ui, sort);

	let mut roots = tree.roots.clone();
	sort_siblings(&mut roots, tree, *sort);
	for root in roots {
		draw_row(ui, tree, root, *sort);
	}
}

fn read_sort(ui: &Ui, sort: &mut SortSpec) {
	let Some(specs) = ui.table_sort_specs_mut() else { return };
	specs.conditional_sort(|specs| {
		*sort = SortSpec::default();
		if let Some(spec) = specs.iter().next() {
			let column = spec.column_idx().min(COLUMNS.len() - 1);
			sort.key = COLUMNS[column].1;
			sort.descending = spec.sort_direction() == Some(TableSortDirection::Descending);
		}
	});
}

fn sort_siblings(indices: &mut [usize], tree: &TreeReport, sort: SortSpec) {
	let value = |row: &Row| match sort.key {
		SortKey::Average => row.summary.avg,
		SortKey::Maximum => row.summary.max,
		SortKey::Percentile => row.summary.p99,
		SortKey::Calls => row.calls,
		SortKey::Order | SortKey::Name => 0.0,
	};
	match sort.key {
		SortKey::Order => {}
		SortKey::Name => indices.sort_by(|&a, &b| tree.rows[a].name.cmp(tree.rows[b].name)),
		_ => indices.sort_by(|&a, &b| value(&tree.rows[a]).total_cmp(&value(&tree.rows[b]))),
	}
	if sort.descending && sort.key != SortKey::Order {
		indices.reverse();
	}
}

fn draw_row(ui: &Ui, tree: &TreeReport, index: usize, sort: SortSpec) {
	let row = &tree.rows[index];
	ui.table_next_row();
	ui.table_next_column();
	let leaf = row.children.is_empty();
	let mut flags = TreeNodeFlags::SPAN_FULL_WIDTH;
	if leaf {
		flags |= TreeNodeFlags::LEAF | TreeNodeFlags::NO_TREE_PUSH_ON_OPEN;
	}
	if row.depth == 0 {
		flags |= TreeNodeFlags::DEFAULT_OPEN;
	}
	let label = format!("{}##{}", row.name, row.path);
	let node = ui.tree_node_config(label.as_str()).flags(flags).push();
	if ui.is_item_hovered() {
		ui.tooltip(|| {
			ui.text(&row.path);
			ui.text(format!(
				"avg {:.3}  min {:.3}  max {:.3}  p99 {:.3} ms",
				row.summary.avg, row.summary.min, row.summary.max, row.summary.p99
			));
			if row.wait {
				ui.text_disabled("Blocked time (waiting on the GPU or the display).");
			}
		});
	}

	ui.table_next_column();
	ui.text_colored(palette::of_share(row.percent), format!("{:8.3}", row.summary.avg));
	ui.table_next_column();
	ui.text(format!("{:8.3}", row.summary.max));
	ui.table_next_column();
	ui.text(format!("{:8.3}", row.summary.p99));
	ui.table_next_column();
	ui.text_colored(palette::of_share(row.percent), format!("{:5.1} %", row.percent));
	ui.table_next_column();
	ui.text(format!("{:5.1}", row.calls));
	ui.table_next_column();
	sparkline(ui, &row.spark, palette::of_name(row.name));

	if let Some(_node) = node {
		if !leaf {
			let mut children = row.children.clone();
			sort_siblings(&mut children, tree, sort);
			for child in children {
				draw_row(ui, tree, child, sort);
			}
		}
	}
}

/// A line of the recent values, scaled to the row's own maximum.
fn sparkline(ui: &Ui, values: &[f32], color: [f32; 4]) {
	let origin = ui.cursor_screen_pos();
	let size = [ui.content_region_avail()[0].max(8.0), ui.text_line_height()];
	ui.dummy(size);
	if values.len() < 2 {
		return;
	}

	let peak = values.iter().copied().fold(1.0e-4f32, f32::max);
	let step = size[0] / (values.len() - 1) as f32;
	let points: Vec<[f32; 2]> = values
		.iter()
		.enumerate()
		.map(|(index, &value)| [origin[0] + index as f32 * step, origin[1] + size[1] * (1.0 - value / peak)])
		.collect();
	ui.get_window_draw_list().add_polyline(points, color).thickness(1.0).build();
}
