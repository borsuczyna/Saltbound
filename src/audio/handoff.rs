//! Lock-free handoff between the game thread and the audio thread.
//!
//! `TripleBuffer` passes the latest `SoundScene` without locks or allocation: the writer fills its
//! private slot and swaps it with the shared "middle" slot; the reader swaps the middle slot with
//! its own whenever the dirty bit is set. Neither side ever waits for the other.
//! `SharedControls` carries the master volume and mute down, and per-layer meters back up.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use super::scene::LAYER_COUNT;

const INDEX_MASK: u8 = 0b011;
const DIRTY: u8 = 0b100;

pub struct TripleBuffer<T: Copy> {
	slots: [UnsafeCell<T>; 3],
	/// Index of the middle slot plus the dirty bit.
	middle: AtomicU8,
}

// The protocol guarantees each slot is accessed by at most one side at a time.
unsafe impl<T: Copy + Send> Sync for TripleBuffer<T> {}

impl<T: Copy> TripleBuffer<T> {
	pub fn new(initial: T) -> Self {
		Self {
			slots: [UnsafeCell::new(initial), UnsafeCell::new(initial), UnsafeCell::new(initial)],
			middle: AtomicU8::new(1),
		}
	}
}

/// Writing end; owned by exactly one thread.
pub struct TripleWriter<T: Copy> {
	shared: std::sync::Arc<TripleBuffer<T>>,
	back: u8,
}

/// Reading end; owned by exactly one thread.
pub struct TripleReader<T: Copy> {
	shared: std::sync::Arc<TripleBuffer<T>>,
	front: u8,
}

pub fn triple_buffer<T: Copy>(initial: T) -> (TripleWriter<T>, TripleReader<T>) {
	let shared = std::sync::Arc::new(TripleBuffer::new(initial));
	(TripleWriter { shared: shared.clone(), back: 0 }, TripleReader { shared, front: 2 })
}

impl<T: Copy> TripleWriter<T> {
	pub fn publish(&mut self, value: T) {
		unsafe { *self.shared.slots[self.back as usize].get() = value };
		let previous = self.shared.middle.swap(self.back | DIRTY, Ordering::AcqRel);
		self.back = previous & INDEX_MASK;
	}
}

impl<T: Copy> TripleReader<T> {
	/// Latest published value, or `None` if nothing new arrived since the previous call.
	pub fn latest(&mut self) -> Option<&T> {
		if self.shared.middle.load(Ordering::Relaxed) & DIRTY == 0 {
			return None;
		}
		let previous = self.shared.middle.swap(self.front, Ordering::AcqRel);
		self.front = previous & INDEX_MASK;
		Some(unsafe { &*self.shared.slots[self.front as usize].get() })
	}
}

/// Atomically shared f32.
#[derive(Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
	pub fn new(value: f32) -> Self {
		Self(AtomicU32::new(value.to_bits()))
	}

	pub fn load(&self) -> f32 {
		f32::from_bits(self.0.load(Ordering::Relaxed))
	}

	pub fn store(&self, value: f32) {
		self.0.store(value.to_bits(), Ordering::Relaxed);
	}
}

/// User controls and meters shared with the audio thread.
pub struct SharedControls {
	pub volume: AtomicF32,
	pub muted: AtomicBool,
	/// RMS of every layer after spatialisation (linear), written by the audio thread.
	pub layer_meters: [AtomicF32; LAYER_COUNT],
	pub output_peak: AtomicF32,
	/// Gain reduction of the limiter (linear, 1 = none).
	pub limiter_gain: AtomicF32,
	/// Device callbacks that found the render-ahead ring empty (audible gaps).
	pub underruns: AtomicU32,
}

impl SharedControls {
	pub fn new(volume: f32) -> Self {
		Self {
			volume: AtomicF32::new(volume),
			muted: AtomicBool::new(false),
			layer_meters: std::array::from_fn(|_| AtomicF32::new(0.0)),
			output_peak: AtomicF32::new(0.0),
			limiter_gain: AtomicF32::new(1.0),
			underruns: AtomicU32::new(0),
		}
	}
}
