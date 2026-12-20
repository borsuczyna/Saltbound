//! Lock-free single-producer / single-consumer ring of interleaved stereo frames.
//!
//! The synthesis thread writes rendered audio ahead of time; the device callback only copies out
//! of the ring. Neither side ever blocks or allocates: the producer sees how much room is free,
//! the consumer how much is ready, and each publishes its position with release ordering after it
//! touched the samples.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Shared {
	samples: Box<[UnsafeCell<[f32; 2]>]>,
	/// Frames ever written (producer-owned).
	written: AtomicUsize,
	/// Frames ever read (consumer-owned).
	read: AtomicUsize,
}

// Each slot is accessed by exactly one side at a time: the producer only writes slots in
// [written, read + capacity), the consumer only reads slots in [read, written).
unsafe impl Sync for Shared {}

pub struct RingWriter {
	shared: Arc<Shared>,
}

pub struct RingReader {
	shared: Arc<Shared>,
}

/// Creates a ring holding up to `capacity` stereo frames.
pub fn stereo_ring(capacity: usize) -> (RingWriter, RingReader) {
	let samples = (0..capacity.max(1)).map(|_| UnsafeCell::new([0.0; 2])).collect();
	let shared = Arc::new(Shared { samples, written: AtomicUsize::new(0), read: AtomicUsize::new(0) });

	(RingWriter { shared: shared.clone() }, RingReader { shared })
}

impl Shared {
	fn capacity(&self) -> usize {
		self.samples.len()
	}

	fn slot(&self, frame: usize) -> *mut [f32; 2] {
		self.samples[frame % self.capacity()].get()
	}
}

impl RingWriter {
	/// Frames currently buffered and not yet played.
	pub fn buffered(&self) -> usize {
		let written = self.shared.written.load(Ordering::Relaxed);
		let read = self.shared.read.load(Ordering::Acquire);
		written - read
	}

	pub fn capacity(&self) -> usize {
		self.shared.capacity()
	}

	/// Appends interleaved stereo frames; the caller never pushes more than `capacity - buffered`.
	pub fn push(&mut self, interleaved: &[f32]) {
		let written = self.shared.written.load(Ordering::Relaxed);
		let read = self.shared.read.load(Ordering::Acquire);
		let room = self.shared.capacity() - (written - read);
		let frames = (interleaved.len() / 2).min(room);
		for (offset, frame) in interleaved.chunks_exact(2).take(frames).enumerate() {
			unsafe { *self.shared.slot(written + offset) = [frame[0], frame[1]] };
		}
		self.shared.written.store(written + frames, Ordering::Release);
	}
}

impl RingReader {
	/// Copies up to `output.len()` frames out of the ring; returns how many were available.
	pub fn pop(&mut self, output: &mut [[f32; 2]]) -> usize {
		let read = self.shared.read.load(Ordering::Relaxed);
		let written = self.shared.written.load(Ordering::Acquire);
		let frames = (written - read).min(output.len());
		for (offset, target) in output.iter_mut().take(frames).enumerate() {
			*target = unsafe { *self.shared.slot(read + offset) };
		}
		self.shared.read.store(read + frames, Ordering::Release);
		frames
	}

	pub fn buffered(&self) -> usize {
		let read = self.shared.read.load(Ordering::Relaxed);
		let written = self.shared.written.load(Ordering::Acquire);
		written - read
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn frames_come_out_in_order_and_never_overflow() {
		let (mut writer, mut reader) = stereo_ring(4);
		writer.push(&[1.0, 1.0, 2.0, 2.0, 3.0, 3.0]);
		writer.push(&[4.0, 4.0, 5.0, 5.0]);
		assert_eq!(writer.buffered(), 4);

		let mut output = [[0.0; 2]; 8];
		assert_eq!(reader.pop(&mut output), 4);
		assert_eq!(output[0], [1.0, 1.0]);
		assert_eq!(output[3], [4.0, 4.0]);
		assert_eq!(reader.pop(&mut output), 0);
	}
}
