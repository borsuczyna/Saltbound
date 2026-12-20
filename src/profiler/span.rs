//! One measured scope of one frame, on the CPU or on the GPU.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
	pub name: &'static str,
	/// Nesting level; 0 for the outermost scopes.
	pub depth: u8,
	/// Milliseconds from the start of the frame (or of the thread's first scope).
	pub start_ms: f64,
	pub duration_ms: f64,
	/// Time spent blocked (fence, vsync), not working.
	pub wait: bool,
}
