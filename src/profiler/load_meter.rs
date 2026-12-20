//! Lock-free load of a real-time worker: time spent working against the time it produced.
//! The audio synthesis thread reports every chunk; the profiler reads the ratio once a frame.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub struct LoadMeter {
	busy_ns: AtomicU64,
	budget_ns: AtomicU64,
}

/// Load of the audio synthesis thread (time to render a chunk / duration of the chunk).
pub static AUDIO_SYNTHESIS: LoadMeter = LoadMeter::new();

impl LoadMeter {
	pub const fn new() -> Self {
		Self { busy_ns: AtomicU64::new(0), budget_ns: AtomicU64::new(0) }
	}

	/// One unit of work took `busy` and produced `budget` of real time (audio, for example).
	pub fn record(&self, busy: Duration, budget: Duration) {
		if !super::is_active() {
			return;
		}
		self.busy_ns.fetch_add(busy.as_nanos() as u64, Ordering::Relaxed);
		self.budget_ns.fetch_add(budget.as_nanos() as u64, Ordering::Relaxed);
	}

	/// Busy / budget since the last call; None when nothing was recorded.
	pub fn take(&self) -> Option<f32> {
		let budget = self.budget_ns.swap(0, Ordering::Relaxed);
		let busy = self.busy_ns.swap(0, Ordering::Relaxed);
		(budget > 0).then(|| busy as f32 / budget as f32)
	}
}
