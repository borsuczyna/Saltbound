//! GPU memory: driver heaps (usage against budget) and our allocations per source group.

use imgui::{TableColumnFlags, TableColumnSetup, TableFlags, Ui};

use crate::profiler::memory::{GroupUsage, HeapBudget};

const MIB: f64 = 1024.0 * 1024.0;

pub fn draw(ui: &Ui, heaps: &[HeapBudget], groups: &[GroupUsage]) {
	for (index, heap) in heaps.iter().enumerate() {
		let kind = if heap.device_local { "device local" } else { "host" };
		if heap.budget > 0 {
			let fraction = (heap.usage as f64 / heap.budget as f64) as f32;
			imgui::ProgressBar::new(fraction.clamp(0.0, 1.0))
				.overlay_text(format!(
					"heap {index} ({kind}): {:.0} of {:.0} MiB budget ({:.0} MiB heap)",
					heap.usage as f64 / MIB,
					heap.budget as f64 / MIB,
					heap.size as f64 / MIB
				))
				.build(ui);
		} else {
			ui.text(format!("heap {index} ({kind}): {:.0} MiB", heap.size as f64 / MIB));
		}
	}
	if heaps.iter().all(|heap| heap.budget == 0) {
		ui.text_disabled("VK_EXT_memory_budget is not available: no driver usage figures.");
	}

	let total: u64 = groups.iter().map(GroupUsage::bytes).sum();
	ui.text(format!("Allocated by the game: {:.1} MiB in {} allocations", total as f64 / MIB, groups.iter().map(|group| group.allocations).sum::<u32>()));
	let flags = TableFlags::ROW_BG | TableFlags::BORDERS_OUTER | TableFlags::BORDERS_INNER_V | TableFlags::SIZING_FIXED_FIT;
	let Some(_table) = ui.begin_table_with_flags("##memory_groups", 5, flags) else { return };
	for (index, name) in ["Group (source)", "Images MiB", "Buffers MiB", "Total MiB", "Allocations"].into_iter().enumerate() {
		let mut setup = TableColumnSetup::new(name);
		setup.flags = if index == 0 { TableColumnFlags::WIDTH_STRETCH } else { TableColumnFlags::WIDTH_FIXED };
		ui.table_setup_column_with(setup);
	}
	ui.table_headers_row();
	for group in groups {
		ui.table_next_row();
		ui.table_next_column();
		ui.text(group.group);
		ui.table_next_column();
		ui.text(format!("{:9.1}", group.image_bytes as f64 / MIB));
		ui.table_next_column();
		ui.text(format!("{:9.1}", group.buffer_bytes as f64 / MIB));
		ui.table_next_column();
		ui.text(format!("{:9.1}", group.bytes() as f64 / MIB));
		ui.table_next_column();
		ui.text(format!("{:6}", group.allocations));
	}
}
