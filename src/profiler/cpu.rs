//! CPU scopes: an RAII guard measures the code until it is dropped.
//!
//! Every thread keeps its finished scopes in a thread-local list. The main thread hands its list
//! over at the frame boundary; other threads (audio synthesis) pass theirs to a shared sink each
//! time their outermost scope ends, without ever blocking on it.

use std::cell::RefCell;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// Most scopes other threads may queue between two frames; the rest is dropped.
const SINK_CAPACITY: usize = 16 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct CpuSpan {
	pub name: &'static str,
	pub depth: u8,
	pub start_ns: u64,
	pub end_ns: u64,
	pub wait: bool,
}

/// A finished outermost scope of a thread other than the main thread, with its inner scopes.
pub struct ThreadSpan {
	pub thread: &'static str,
	pub span: CpuSpan,
}

#[derive(Default)]
struct ThreadSpans {
	depth: u8,
	spans: Vec<CpuSpan>,
	is_main: bool,
	name: Option<&'static str>,
}

thread_local! {
	static THREAD: RefCell<ThreadSpans> = RefCell::new(ThreadSpans::default());
}

static SINK: Mutex<Vec<ThreadSpan>> = Mutex::new(Vec::new());

/// Nanoseconds since the first call in this process.
pub fn now_ns() -> u64 {
	static EPOCH: OnceLock<Instant> = OnceLock::new();
	EPOCH.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// Marks the calling thread as the one whose scopes make up the frame.
pub fn register_main_thread() {
	THREAD.with(|thread| thread.borrow_mut().is_main = true);
}

/// Measures from `new` until drop. Created by `profile!` / `profile_wait!`.
#[must_use = "the scope ends when this guard is dropped"]
pub struct CpuScope {
	name: &'static str,
	start_ns: u64,
	depth: u8,
	wait: bool,
	armed: bool,
}

impl CpuScope {
	#[inline]
	pub fn new(name: &'static str, wait: bool) -> Self {
		if !super::is_active() {
			return Self { name, start_ns: 0, depth: 0, wait, armed: false };
		}

		let depth = THREAD.with(|thread| {
			let mut thread = thread.borrow_mut();
			let depth = thread.depth;
			thread.depth = depth.saturating_add(1);
			depth
		});
		Self { name, start_ns: now_ns(), depth, wait, armed: true }
	}
}

impl Drop for CpuScope {
	#[inline]
	fn drop(&mut self) {
		if !self.armed {
			return;
		}

		let span = CpuSpan { name: self.name, depth: self.depth, start_ns: self.start_ns, end_ns: now_ns(), wait: self.wait };
		THREAD.with(|thread| {
			let mut thread = thread.borrow_mut();
			thread.depth = thread.depth.saturating_sub(1);
			thread.spans.push(span);
			if !thread.is_main && thread.depth == 0 {
				flush_to_sink(&mut thread);
			}
		});
	}
}

fn flush_to_sink(thread: &mut ThreadSpans) {
	let name = *thread.name.get_or_insert_with(|| {
		let name = std::thread::current().name().unwrap_or("worker").to_string();
		Box::leak(name.into_boxed_str())
	});
	// A busy sink (the main thread is reading it) costs this batch, never a wait.
	if let Ok(mut sink) = SINK.try_lock() {
		let room = SINK_CAPACITY.saturating_sub(sink.len());
		sink.extend(thread.spans.drain(..).take(room).map(|span| ThreadSpan { thread: name, span }));
	}
	thread.spans.clear();
}

/// The main thread's scopes finished since the last call.
pub fn take_main_spans(out: &mut Vec<CpuSpan>) {
	THREAD.with(|thread| {
		let mut thread = thread.borrow_mut();
		out.clear();
		out.append(&mut thread.spans);
	});
}

/// Scopes other threads finished since the last call.
pub fn take_thread_spans(out: &mut Vec<ThreadSpan>) {
	out.clear();
	if let Ok(mut sink) = SINK.lock() {
		out.append(&mut sink);
	}
}
