//! In-game profiler: CPU scopes on every thread, GPU timestamps of every pass, frame times, audio
//! synthesis load and GPU memory, shown on the Profiler page of the Tab panel and in the F3 window.
//!
//! * CPU: `let _scope = profile!("physics.step");` measures until the end of the block;
//!   `profile_wait!` marks time spent blocked (fences, vsync).
//! * GPU: `let _gpu = dispatcher.gpu_scope("flora");` or `dispatcher.gpu_mark("cull")`, see
//!   `renderer::gpu_profiler`.
//!
//! Measuring is on only while a profiler view is shown (or "Capture in background", or
//! SALTBOUND_PROFILE=1); otherwise a scope costs one relaxed atomic load. See docs/profiler.md.

pub mod cpu;
pub mod export;
pub mod load_meter;
pub mod memory;
pub mod report;
pub mod ring;
pub mod span;
pub mod state;
pub mod stats;
pub mod tree;
pub mod ui;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

pub use cpu::CpuScope;
pub use span::Span;
pub use state::{GpuStatus, ProfilerState};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Option<ProfilerState>> = Mutex::new(None);

/// Measures the rest of the enclosing block on the CPU: `let _scope = profile!("game.update");`
#[macro_export]
macro_rules! profile {
	($name:expr) => {
		$crate::profiler::CpuScope::new($name, false)
	};
}

/// Like `profile!`, for time spent blocked (fence waits, swapchain acquire, present).
#[macro_export]
macro_rules! profile_wait {
	($name:expr) => {
		$crate::profiler::CpuScope::new($name, true)
	};
}

/// Whether this frame is measured.
#[inline]
pub fn is_active() -> bool {
	ACTIVE.load(Ordering::Relaxed)
}

/// Runs `f` on the profiler's state (created on first use).
pub fn with_state<R>(f: impl FnOnce(&mut ProfilerState) -> R) -> R {
	let mut guard: MutexGuard<Option<ProfilerState>> = STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
	f(guard.get_or_insert_with(ProfilerState::new))
}

/// Call once from the thread that runs the frame loop, before the first frame.
pub fn init_main_thread() {
	cpu::register_main_thread();
	let active = with_state(|state| state.is_forced());
	ACTIVE.store(active, Ordering::Relaxed);
}

/// Call at the start of every frame: closes the previous frame and decides whether to measure.
pub fn frame_boundary() {
	let now = cpu::now_ns();
	let active = with_state(|state| state.frame_boundary(now));
	ACTIVE.store(active, Ordering::Relaxed);
}

/// A finished GPU frame (from the GPU profiler).
pub fn add_gpu_frame(frame_ms: f64, spans: &[Span]) {
	with_state(|state| state.add_gpu_frame(frame_ms, spans));
}

pub fn set_gpu_status(status: GpuStatus) {
	with_state(|state| state.gpu_status = status);
}

/// F3: shows or hides the profiler window.
pub fn toggle_overlay() {
	with_state(|state| state.overlay = !state.overlay);
}

pub fn overlay_visible() -> bool {
	with_state(|state| state.overlay)
}
