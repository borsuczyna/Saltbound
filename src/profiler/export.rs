//! The report as plain text (clipboard), CSV and JSON (`profile_<unix seconds>.csv/.json` in the
//! working directory).

use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use super::memory::{GroupUsage, HeapBudget};
use super::report::{Report, TreeReport};
use super::stats::Summary;

const MIB: f64 = 1024.0 * 1024.0;

fn sections(report: &Report) -> [(&'static str, &TreeReport); 3] {
	[("gpu", &report.gpu_tree), ("cpu", &report.cpu), ("thread", &report.threads)]
}

/// Aligned table for pasting into a chat or an issue.
pub fn to_text(report: &Report) -> String {
	let mut text = String::new();
	let line = |text: &mut String, name: &str, summary: &Summary| {
		let _ = writeln!(
			text,
			"{name:<14} avg {:7.3}  min {:7.3}  max {:7.3}  p99 {:7.3} ms",
			summary.avg, summary.min, summary.max, summary.p99
		);
	};
	let _ = writeln!(text, "Saltbound profile, {} frames", report.frames);
	line(&mut text, "CPU frame", &report.wall);
	line(&mut text, "CPU busy", &report.busy);
	line(&mut text, "Waits", &report.wait);
	line(&mut text, "GPU frame", &report.gpu);
	if let Some(load) = &report.audio_load {
		let _ = writeln!(text, "{:<14} avg {:6.1} %  max {:6.1} %", "Audio load", load.avg * 100.0, load.max * 100.0);
	}

	for (kind, tree) in sections(report) {
		let _ = writeln!(text, "\n{:<48} {:>8} {:>8} {:>8} {:>7} {:>6}", kind.to_uppercase(), "avg ms", "max ms", "p99 ms", "%", "calls");
		for index in tree.ordered() {
			let row = &tree.rows[index];
			let label = format!("{}{}", "  ".repeat(row.depth as usize), row.name);
			let _ = writeln!(
				text,
				"{label:<48} {:8.3} {:8.3} {:8.3} {:6.1}% {:6.1}",
				row.summary.avg, row.summary.max, row.summary.p99, row.percent, row.calls
			);
		}
	}
	text
}

pub fn to_csv(report: &Report) -> String {
	let mut csv = String::from("kind,path,depth,avg_ms,min_ms,max_ms,p99_ms,percent_of_frame,calls_per_frame,wait\n");
	let frame_rows = [("frame", "cpu_frame", &report.wall), ("frame", "cpu_busy", &report.busy), ("frame", "waits", &report.wait), ("frame", "gpu_frame", &report.gpu)];
	for (kind, name, summary) in frame_rows {
		let _ = writeln!(csv, "{kind},{name},0,{:.4},{:.4},{:.4},{:.4},100,1,false", summary.avg, summary.min, summary.max, summary.p99);
	}
	for (kind, tree) in sections(report) {
		for index in tree.ordered() {
			let row = &tree.rows[index];
			let summary = &row.summary;
			let _ = writeln!(
				csv,
				"{kind},\"{}\",{},{:.4},{:.4},{:.4},{:.4},{:.2},{:.2},{}",
				row.path.replace('"', "'"),
				row.depth,
				summary.avg,
				summary.min,
				summary.max,
				summary.p99,
				row.percent,
				row.calls,
				row.wait
			);
		}
	}
	csv
}

pub fn to_json(report: &Report, heaps: &[HeapBudget], groups: &[GroupUsage]) -> String {
	let summary = |summary: &Summary| {
		format!(
			"{{\"avg_ms\":{:.4},\"min_ms\":{:.4},\"max_ms\":{:.4},\"p99_ms\":{:.4}}}",
			summary.avg, summary.min, summary.max, summary.p99
		)
	};
	let mut json = String::from("{\n");
	let _ = writeln!(json, "\"frames\":{},", report.frames);
	let _ = writeln!(json, "\"cpu_frame\":{},", summary(&report.wall));
	let _ = writeln!(json, "\"cpu_busy\":{},", summary(&report.busy));
	let _ = writeln!(json, "\"waits\":{},", summary(&report.wait));
	let _ = writeln!(json, "\"gpu_frame\":{},", summary(&report.gpu));
	if let Some(load) = &report.audio_load {
		let _ = writeln!(json, "\"audio_load\":{{\"avg\":{:.4},\"max\":{:.4}}},", load.avg, load.max);
	}

	for (kind, tree) in sections(report) {
		let rows: Vec<String> = tree
			.ordered()
			.into_iter()
			.map(|index| {
				let row = &tree.rows[index];
				format!(
					"{{\"path\":\"{}\",\"depth\":{},\"stats\":{},\"percent\":{:.2},\"calls\":{:.2},\"wait\":{}}}",
					escape(&row.path),
					row.depth,
					summary(&row.summary),
					row.percent,
					row.calls,
					row.wait
				)
			})
			.collect();
		let _ = writeln!(json, "\"{kind}\":[\n{}\n],", rows.join(",\n"));
	}

	let last: Vec<String> = report
		.last_gpu_frame
		.iter()
		.map(|span| format!("{{\"name\":\"{}\",\"depth\":{},\"start_ms\":{:.4},\"ms\":{:.4}}}", escape(span.name), span.depth, span.start_ms, span.duration_ms))
		.collect();
	let _ = writeln!(json, "\"last_gpu_frame\":[\n{}\n],", last.join(",\n"));

	let heaps: Vec<String> = heaps
		.iter()
		.map(|heap| {
			format!(
				"{{\"device_local\":{},\"size_mib\":{:.1},\"usage_mib\":{:.1},\"budget_mib\":{:.1}}}",
				heap.device_local,
				heap.size as f64 / MIB,
				heap.usage as f64 / MIB,
				heap.budget as f64 / MIB
			)
		})
		.collect();
	let _ = writeln!(json, "\"heaps\":[{}],", heaps.join(","));
	let groups: Vec<String> = groups
		.iter()
		.map(|group| {
			format!(
				"{{\"group\":\"{}\",\"buffers_mib\":{:.2},\"images_mib\":{:.2},\"allocations\":{}}}",
				escape(group.group),
				group.buffer_bytes as f64 / MIB,
				group.image_bytes as f64 / MIB,
				group.allocations
			)
		})
		.collect();
	let _ = writeln!(json, "\"allocations\":[\n{}\n]", groups.join(",\n"));
	json.push_str("}\n");
	json
}

fn escape(text: &str) -> String {
	text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Writes `contents` to `profile_<unix seconds>.<extension>`; returns the file name.
pub fn save(extension: &str, contents: &str) -> std::io::Result<String> {
	let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0);
	let name = format!("profile_{seconds}.{extension}");
	std::fs::write(&name, contents)?;
	Ok(name)
}
