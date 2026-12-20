//! Scopes of many frames merged into a tree: one node per path (parent + name), each with the
//! history of its milliseconds per frame.

use std::collections::HashMap;

use super::ring::Ring;
use super::span::Span;

pub struct ScopeNode {
	pub name: &'static str,
	pub parent: Option<usize>,
	pub children: Vec<usize>,
	pub depth: u8,
	pub wait: bool,
	/// Milliseconds per frame (all calls of the frame summed).
	pub history: Ring<f32>,
	/// Calls per frame.
	pub calls: Ring<u16>,
	frame_ms: f64,
	frame_calls: u16,
}

pub struct ScopeTree {
	pub nodes: Vec<ScopeNode>,
	pub roots: Vec<usize>,
	lookup: HashMap<(usize, &'static str), usize>,
	capacity: usize,
	frames: usize,
}

/// Key of the roots in `lookup` (no node has this index).
const NO_PARENT: usize = usize::MAX;

impl ScopeTree {
	pub fn new(capacity: usize) -> Self {
		Self { nodes: Vec::new(), roots: Vec::new(), lookup: HashMap::new(), capacity, frames: 0 }
	}

	pub fn clear(&mut self) {
		self.nodes.clear();
		self.roots.clear();
		self.lookup.clear();
		self.frames = 0;
	}

	/// Adds one frame of spans in pre-order (each parent before its children).
	pub fn add_frame(&mut self, spans: &[Span]) {
		self.add_spans(None, spans);
		self.end_frame();
	}

	/// Adds spans below `parent` (pre-order) to the frame being built; call `end_frame` after.
	pub fn add_spans(&mut self, parent: Option<usize>, spans: &[Span]) {
		let mut stack: Vec<usize> = Vec::with_capacity(16);
		for span in spans {
			stack.truncate(span.depth as usize);
			let node_parent = stack.last().copied().or(parent);
			let node = self.node(node_parent, span.name, span.wait);
			self.nodes[node].frame_ms += span.duration_ms;
			self.nodes[node].frame_calls = self.nodes[node].frame_calls.saturating_add(1);
			stack.push(node);
		}
	}

	/// Adds `milliseconds` to a node of its own (a thread root, for example) and returns it.
	pub fn add_value(&mut self, parent: Option<usize>, name: &'static str, milliseconds: f64) -> usize {
		let node = self.node(parent, name, false);
		self.nodes[node].frame_ms += milliseconds;
		self.nodes[node].frame_calls = self.nodes[node].frame_calls.saturating_add(1);
		node
	}

	/// Closes the frame: every node records its total (0 when it did not run).
	pub fn end_frame(&mut self) {
		for node in &mut self.nodes {
			node.history.push(node.frame_ms as f32);
			node.calls.push(node.frame_calls);
			node.frame_ms = 0.0;
			node.frame_calls = 0;
		}
		self.frames += 1;
	}

	/// Finds or creates the node `name` below `parent`.
	fn node(&mut self, parent: Option<usize>, name: &'static str, wait: bool) -> usize {
		let key = (parent.unwrap_or(NO_PARENT), name);
		if let Some(&index) = self.lookup.get(&key) {
			return index;
		}

		let index = self.nodes.len();
		let depth = parent.map_or(0, |parent| self.nodes[parent].depth + 1);
		let mut history = Ring::new(self.capacity);
		let mut calls = Ring::new(self.capacity);
		// A late scope did not run in the frames before it appeared.
		for _ in 0..self.frames.min(self.capacity) {
			history.push(0.0);
			calls.push(0);
		}
		self.nodes.push(ScopeNode {
			name,
			parent,
			children: Vec::new(),
			depth,
			wait,
			history,
			calls,
			frame_ms: 0.0,
			frame_calls: 0,
		});
		match parent {
			Some(parent) => self.nodes[parent].children.push(index),
			None => self.roots.push(index),
		}
		self.lookup.insert(key, index);
		index
	}

	/// "physics / rapier" style path of a node.
	pub fn path(&self, node: usize) -> String {
		let mut names = vec![self.nodes[node].name];
		let mut current = self.nodes[node].parent;
		while let Some(parent) = current {
			names.push(self.nodes[parent].name);
			current = self.nodes[parent].parent;
		}
		names.reverse();
		names.join(" / ")
	}
}

#[cfg(test)]
mod tests {
	use super::ScopeTree;
	use crate::profiler::span::Span;

	fn span(name: &'static str, depth: u8, duration_ms: f64) -> Span {
		Span { name, depth, start_ms: 0.0, duration_ms, wait: false }
	}

	#[test]
	fn merges_paths_and_sums_repeated_calls() {
		let mut tree = ScopeTree::new(16);
		tree.add_frame(&[span("update", 0, 3.0), span("physics", 1, 2.0), span("physics", 1, 0.5), span("render", 0, 4.0)]);
		tree.add_frame(&[span("update", 0, 1.0)]);

		assert_eq!(tree.roots.len(), 2);
		let update = tree.roots[0];
		let physics = tree.nodes[update].children[0];
		assert_eq!(tree.path(physics), "update / physics");
		assert_eq!(tree.nodes[physics].history.latest(2).collect::<Vec<f32>>(), vec![2.5, 0.0]);
		assert_eq!(tree.nodes[physics].calls.latest(2).collect::<Vec<u16>>(), vec![2, 0]);
		assert_eq!(tree.nodes[update].history.latest(2).collect::<Vec<f32>>(), vec![3.0, 1.0]);
	}

	#[test]
	fn late_scopes_are_padded_with_zeros() {
		let mut tree = ScopeTree::new(16);
		tree.add_frame(&[span("a", 0, 1.0)]);
		tree.add_frame(&[span("a", 0, 1.0)]);
		tree.add_frame(&[span("b", 0, 2.0)]);

		let b = tree.roots[1];
		assert_eq!(tree.nodes[b].history.latest(16).collect::<Vec<f32>>(), vec![0.0, 0.0, 2.0]);
	}

	#[test]
	fn same_name_under_different_parents() {
		let mut tree = ScopeTree::new(4);
		tree.add_frame(&[span("x", 0, 1.0), span("copy", 1, 1.0), span("y", 0, 1.0), span("copy", 1, 1.0)]);

		assert_eq!(tree.nodes.len(), 4);
	}
}
