//! Render-ahead synthesis thread.
//!
//! `WaterSynth` runs here, not in the device callback: the thread keeps the ring between
//! `LOW_WATER_FRAMES` and `TARGET_FRAMES` ahead of playback, picking up the newest sound scene for
//! every chunk it renders. A slow block or a CPU spike in the game then only eats into the buffered
//! lead instead of tearing the output. The callback wakes the thread when the lead runs low; the
//! thread also wakes on its own every `PARK_TIMEOUT`.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{JoinHandle, Thread};
use std::time::{Duration, Instant};

use super::engine::WaterSynth;
use super::handoff::{SharedControls, TripleReader};
use super::ring::RingWriter;
use super::scene::SoundScene;

/// Ring capacity (stereo frames): 85 ms at 48 kHz.
pub const RING_FRAMES: usize = 4096;
/// Lead the thread renders up to (64 ms at 48 kHz) ...
const TARGET_FRAMES: usize = 3072;
/// ... and below which the callback wakes it early (43 ms at 48 kHz).
const LOW_WATER_FRAMES: usize = 2048;
/// Frames rendered per step; the scene is refreshed between steps.
const CHUNK_FRAMES: usize = 256;
const PARK_TIMEOUT: Duration = Duration::from_millis(4);

pub struct SynthesisThread {
	thread: Thread,
	running: Arc<AtomicBool>,
	handle: Option<JoinHandle<()>>,
}

impl SynthesisThread {
	pub fn start(
		synth: WaterSynth,
		reader: TripleReader<SoundScene>,
		controls: Arc<SharedControls>,
		writer: RingWriter,
	) -> Result<Self, String> {
		let running = Arc::new(AtomicBool::new(true));
		let flag = running.clone();
		let handle = std::thread::Builder::new()
			.name("saltbound-audio-synth".into())
			.spawn(move || run(synth, reader, controls, writer, flag))
			.map_err(|error| error.to_string())?;

		Ok(Self { thread: handle.thread().clone(), running, handle: Some(handle) })
	}

	/// Called by the device callback after it consumed audio.
	pub fn wake_if_low(&self, buffered: usize) {
		if buffered < LOW_WATER_FRAMES {
			self.thread.unpark();
		}
	}
}

impl Drop for SynthesisThread {
	fn drop(&mut self) {
		self.running.store(false, Ordering::Relaxed);
		self.thread.unpark();
		if let Some(handle) = self.handle.take() {
			let _ = handle.join();
		}
	}
}

fn run(
	mut synth: WaterSynth,
	mut reader: TripleReader<SoundScene>,
	controls: Arc<SharedControls>,
	mut writer: RingWriter,
	running: Arc<AtomicBool>,
) {
	let mut chunk = vec![0.0f32; CHUNK_FRAMES * 2];
	let mut failed = false;
	let target = TARGET_FRAMES.min(writer.capacity());
	let chunk_duration = Duration::from_secs_f64(CHUNK_FRAMES as f64 / synth.sample_rate().max(1.0) as f64);

	while running.load(Ordering::Relaxed) {
		while writer.buffered() + CHUNK_FRAMES <= target {
			// Profiler: the chunk as a scope of this thread, and its time against the audio it makes.
			let _scope = crate::profile!("synthesis_chunk");
			let started = Instant::now();
			if !failed {
				// A panic in a synthesis model silences the audio instead of killing the thread.
				failed = catch_unwind(AssertUnwindSafe(|| {
					if let Some(scene) = reader.latest() {
						synth.set_scene(scene);
					}
					synth.render(&mut chunk, 2, &controls);
				}))
				.is_err();
			}
			if failed {
				chunk.fill(0.0);
			}
			writer.push(&chunk);
			crate::profiler::load_meter::AUDIO_SYNTHESIS.record(started.elapsed(), chunk_duration);
		}
		std::thread::park_timeout(PARK_TIMEOUT);
	}
}
