//! Book-keeping of one frame's GPU scopes, independent of Vulkan: which timestamp query opens and
//! closes each scope, and the conversion of the read-back timestamps into spans.
//!
//! Every method that needs a new timestamp returns the query index to write (None when the pool
//! is full). A timestamp marks the moment all earlier work has finished, so the "last boundary" is
//! simply the newest timestamp written:
//! * `begin` / `end` open and close an explicit scope;
//! * `mark("name")` closes a scope that started at the last boundary (flat stage lists);
//! * `mark("group/name")` also groups consecutive marks under an automatic parent "group".

use crate::profiler::Span;

#[derive(Clone, Copy, Debug)]
pub struct PendingScope {
	pub name: &'static str,
	pub depth: u8,
	pub begin: Option<u32>,
	pub end: Option<u32>,
}

#[derive(Clone, Copy)]
struct OpenScope {
	index: usize,
	automatic: bool,
}

pub struct ScopeRecorder {
	capacity: u32,
	next_query: u32,
	last_query: Option<u32>,
	scopes: Vec<PendingScope>,
	open: Vec<OpenScope>,
}

impl ScopeRecorder {
	pub fn new(capacity: u32) -> Self {
		Self { capacity, next_query: 0, last_query: None, scopes: Vec::with_capacity(96), open: Vec::with_capacity(8) }
	}

	/// Queries written so far.
	pub fn used(&self) -> u32 {
		self.next_query
	}

	pub fn into_scopes(self) -> Vec<PendingScope> {
		self.scopes
	}

	/// The last query is kept for `finish`, so a full pool still closes the frame.
	fn allocate(&mut self, for_finish: bool) -> Option<u32> {
		let limit = if for_finish { self.capacity } else { self.capacity.saturating_sub(1) };
		if self.next_query >= limit {
			return None;
		}
		let query = self.next_query;
		self.next_query += 1;
		self.last_query = Some(query);
		Some(query)
	}

	fn depth(&self) -> u8 {
		self.open.len().min(u8::MAX as usize) as u8
	}

	/// Opens an explicit scope.
	pub fn begin(&mut self, name: &'static str) -> Option<u32> {
		self.close_automatic(0);
		let depth = self.depth();
		let query = self.allocate(false);
		self.open.push(OpenScope { index: self.scopes.len(), automatic: false });
		self.scopes.push(PendingScope { name, depth, begin: query, end: None });
		query
	}

	/// Closes the innermost explicit scope (and the automatic groups inside it).
	pub fn end(&mut self) -> Option<u32> {
		self.close_automatic(0);
		let open = self.open.pop()?;
		let query = self.allocate(false);
		self.scopes[open.index].end = query;
		query
	}

	/// Closes a stage that began at the last boundary; "a/b/name" nests it in groups "a" and "b".
	pub fn mark(&mut self, path: &'static str) -> Option<u32> {
		let mut segments: Vec<&'static str> = path.split('/').filter(|segment| !segment.is_empty()).collect();
		let name = segments.pop().unwrap_or(path);

		let open_groups = self.open_automatic_names();
		let shared = open_groups.iter().zip(&segments).take_while(|(open, wanted)| open == wanted).count();
		self.close_automatic(shared);
		for &group in &segments[shared..] {
			let depth = self.depth();
			self.open.push(OpenScope { index: self.scopes.len(), automatic: true });
			self.scopes.push(PendingScope { name: group, depth, begin: self.last_query, end: None });
		}

		let begin = self.last_query;
		let depth = self.depth();
		let query = self.allocate(false);
		self.scopes.push(PendingScope { name, depth, begin, end: query });
		query
	}

	/// Closes everything still open with one last timestamp.
	pub fn finish(&mut self) -> Option<u32> {
		self.close_automatic(0);
		if self.open.is_empty() {
			return None;
		}
		let query = self.allocate(true);
		for open in self.open.drain(..) {
			self.scopes[open.index].end = query;
		}
		query
	}

	/// Names of the automatic groups on top of the stack, outermost first.
	fn open_automatic_names(&self) -> Vec<&'static str> {
		let count = self.open.iter().rev().take_while(|open| open.automatic).count();
		self.open[self.open.len() - count..].iter().map(|open| self.scopes[open.index].name).collect()
	}

	/// Closes automatic groups on top of the stack until `keep` of them remain, at the last boundary.
	fn close_automatic(&mut self, keep: usize) {
		let mut count = self.open.iter().rev().take_while(|open| open.automatic).count();
		while count > keep {
			let open = self.open.pop().expect("counted above");
			self.scopes[open.index].end = self.last_query;
			count -= 1;
		}
	}
}

/// Turns timestamps into spans. The first scope is the frame itself: it is left out, the rest
/// move up one level and start at its begin. Returns the frame's milliseconds and the spans.
pub fn resolve(scopes: &[PendingScope], stamps: &[u64], period_ns: f64, valid_bits: u32) -> Option<(f64, Vec<Span>)> {
	let mask = if valid_bits >= 64 { u64::MAX } else { (1u64 << valid_bits) - 1 };
	let stamp = |query: Option<u32>| query.and_then(|query| stamps.get(query as usize)).map(|&value| value & mask);
	let elapsed_ms = |from: u64, to: u64| (to.wrapping_sub(from) & mask) as f64 * period_ns * 1.0e-6;

	let frame = scopes.first()?;
	let origin = stamp(frame.begin)?;
	let frame_ms = elapsed_ms(origin, stamp(frame.end)?);

	let mut spans = Vec::with_capacity(scopes.len());
	for scope in &scopes[1..] {
		let (Some(begin), Some(end)) = (stamp(scope.begin), stamp(scope.end)) else { continue };
		spans.push(Span {
			name: scope.name,
			depth: scope.depth.saturating_sub(1),
			start_ms: elapsed_ms(origin, begin),
			duration_ms: elapsed_ms(begin, end),
			wait: false,
		});
	}
	Some((frame_ms, spans))
}

#[cfg(test)]
mod tests {
	use super::{resolve, ScopeRecorder};

	/// Records a frame and resolves it with timestamp = 10 * query index (1 ns ticks).
	fn record(build: impl FnOnce(&mut ScopeRecorder)) -> (f64, Vec<(String, u8, f64, f64)>) {
		let mut recorder = ScopeRecorder::new(64);
		recorder.begin("frame");
		build(&mut recorder);
		recorder.finish();
		let stamps: Vec<u64> = (0..recorder.used() as u64).map(|query| query * 10_000_000).collect();
		let (frame_ms, spans) = resolve(&recorder.into_scopes(), &stamps, 0.1, 64).unwrap();
		let spans = spans.into_iter().map(|span| (span.name.to_string(), span.depth, span.start_ms, span.duration_ms)).collect();
		(frame_ms, spans)
	}

	#[test]
	fn marks_split_the_frame_into_stages() {
		let (frame_ms, spans) = record(|recorder| {
			recorder.mark("ocean");
			recorder.mark("atmosphere");
		});

		assert_eq!(frame_ms, 3.0);
		assert_eq!(spans, vec![("ocean".into(), 0, 0.0, 1.0), ("atmosphere".into(), 0, 1.0, 1.0)]);
	}

	#[test]
	fn explicit_scopes_nest() {
		let (_, spans) = record(|recorder| {
			recorder.begin("simulation");
			recorder.mark("water");
			recorder.mark("sand");
			recorder.end();
		});

		assert_eq!(
			spans,
			vec![("simulation".into(), 0, 1.0, 3.0), ("water".into(), 1, 1.0, 1.0), ("sand".into(), 1, 2.0, 1.0)]
		);
	}

	#[test]
	fn path_marks_group_automatically() {
		let (_, spans) = record(|recorder| {
			recorder.mark("water/substeps");
			recorder.mark("water/surface");
			recorder.mark("sand/evolve");
			recorder.mark("caustics");
		});

		assert_eq!(
			spans,
			vec![
				("water".into(), 0, 0.0, 2.0),
				("substeps".into(), 1, 0.0, 1.0),
				("surface".into(), 1, 1.0, 1.0),
				("sand".into(), 0, 2.0, 1.0),
				("evolve".into(), 1, 2.0, 1.0),
				("caustics".into(), 0, 3.0, 1.0),
			]
		);
	}

	#[test]
	fn a_full_pool_drops_scopes_without_breaking_the_frame() {
		let mut recorder = ScopeRecorder::new(3);
		recorder.begin("frame");
		recorder.mark("a");
		assert_eq!(recorder.mark("b"), None);
		assert_eq!(recorder.finish(), Some(2));

		let (frame_ms, spans) = resolve(&recorder.into_scopes(), &[0, 1_000_000, 2_000_000], 1.0, 64).unwrap();
		assert_eq!(frame_ms, 2.0);
		assert_eq!(spans.len(), 1);
	}

	#[test]
	fn timestamps_wrap_within_the_valid_bits() {
		let mut recorder = ScopeRecorder::new(8);
		recorder.begin("frame");
		recorder.mark("a");
		recorder.finish();
		// 8 valid bits: 250 -> 4 -> 9 is 10 + 5 ticks.
		let (frame_ms, spans) = resolve(&recorder.into_scopes(), &[250, 4, 9], 1.0e6, 8).unwrap();

		assert_eq!(frame_ms, 15.0);
		assert_eq!(spans[0].duration_ms, 10.0);
	}
}
