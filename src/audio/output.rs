//! Real-time output through cpal on a dedicated thread.
//!
//! The owner thread opens the default output device, builds the stream and then just waits for
//! the shutdown signal; cpal runs the data callback on its own high-priority thread. Synthesis
//! runs ahead of playback on a separate thread (`synthesis_thread.rs`) into a lock-free ring; the
//! callback only copies from that ring, so it never locks, allocates, blocks or does heavy work.
//! Without a usable device the game simply runs silently.

use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use super::engine::{WaterSynth, PREFERRED_SAMPLE_RATE};
use super::handoff::{SharedControls, TripleReader};
use super::ring::stereo_ring;
use super::scene::SoundScene;
use super::synthesis_thread::{SynthesisThread, RING_FRAMES};

/// Frames copied per step inside the device callback.
const CALLBACK_CHUNK_FRAMES: usize = 512;

pub struct OutputDevice {
	shutdown: Option<mpsc::Sender<()>>,
	thread: Option<JoinHandle<()>>,
}

impl OutputDevice {
	/// Starts the audio thread. Returns `None` only if the thread itself cannot be spawned.
	pub fn start(reader: TripleReader<SoundScene>, controls: Arc<SharedControls>) -> Option<Self> {
		let (sender, receiver) = mpsc::channel::<()>();
		let thread = std::thread::Builder::new()
			.name("saltbound-audio".into())
			.spawn(move || {
				let stream = match open_stream(reader, controls) {
					Ok(stream) => stream,
					Err(message) => {
						eprintln!("audio disabled: {message}");
						return;
					}
				};
				// Park until the game shuts the audio down (or drops the sender).
				let _ = receiver.recv();
				drop(stream);
			})
			.ok()?;

		Some(Self { shutdown: Some(sender), thread: Some(thread) })
	}
}

impl Drop for OutputDevice {
	fn drop(&mut self) {
		if let Some(sender) = self.shutdown.take() {
			let _ = sender.send(());
		}
		if let Some(thread) = self.thread.take() {
			let _ = thread.join();
		}
	}
}

/// Picks 48 kHz floating point stereo when the device offers it, else the device default.
fn choose_config(device: &cpal::Device) -> Result<(StreamConfig, SampleFormat), String> {
	if let Ok(configurations) = device.supported_output_configs() {
		for range in configurations {
			let rate_fits = range.min_sample_rate() <= PREFERRED_SAMPLE_RATE && range.max_sample_rate() >= PREFERRED_SAMPLE_RATE;
			if rate_fits && range.channels() >= 2 && range.sample_format() == SampleFormat::F32 {
				let supported = range.with_sample_rate(PREFERRED_SAMPLE_RATE);
				return Ok((supported.config(), SampleFormat::F32));
			}
		}
	}
	let default = device.default_output_config().map_err(|error| error.to_string())?;
	Ok((default.config(), default.sample_format()))
}

fn open_stream(reader: TripleReader<SoundScene>, controls: Arc<SharedControls>) -> Result<cpal::Stream, String> {
	let host = cpal::default_host();
	let device = host.default_output_device().ok_or("no output device")?;
	let (config, format) = choose_config(&device)?;
	println!("audio: {} Hz, {} channels, {format:?}", config.sample_rate, config.channels);
	let stream = match format {
		SampleFormat::F32 => build::<f32>(&device, config, reader, controls),
		SampleFormat::I16 => build::<i16>(&device, config, reader, controls),
		SampleFormat::I32 => build::<i32>(&device, config, reader, controls),
		SampleFormat::U16 => build::<u16>(&device, config, reader, controls),
		other => return Err(format!("unsupported sample format {other:?}")),
	}?;
	stream.play().map_err(|error| error.to_string())?;
	Ok(stream)
}

fn build<T>(
	device: &cpal::Device,
	config: StreamConfig,
	reader: TripleReader<SoundScene>,
	controls: Arc<SharedControls>,
) -> Result<cpal::Stream, String>
where
	T: SizedSample + FromSample<f32>,
{
	let channels = config.channels as usize;
	let (writer, mut ring) = stereo_ring(RING_FRAMES);
	let synthesis = SynthesisThread::start(WaterSynth::new(config.sample_rate as f32), reader, controls.clone(), writer)?;
	let mut frames = vec![[0.0f32; 2]; CALLBACK_CHUNK_FRAMES];

	// The callback only copies already rendered audio: it can never miss its deadline because
	// synthesis took long. A ring running dry (the synthesis thread starved) plays silence and
	// is counted in `SharedControls::underruns`.
	let callback = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
		for chunk in data.chunks_mut(CALLBACK_CHUNK_FRAMES * channels.max(1)) {
			let wanted = chunk.len() / channels.max(1);
			let available = ring.pop(&mut frames[..wanted]);
			if available < wanted {
				frames[available..wanted].fill([0.0; 2]);
				controls.underruns.fetch_add(1, Ordering::Relaxed);
			}
			write_frames(chunk, &frames[..wanted], channels);
		}
		synthesis.wake_if_low(ring.buffered());
	};
	let errors = |error: cpal::Error| eprintln!("audio stream error: {error}");
	device.build_output_stream(config, callback, errors, None).map_err(|error| error.to_string())
}

/// Interleaves stereo frames into the device layout (mono = average, extra channels silent).
fn write_frames<T: SizedSample + FromSample<f32>>(output: &mut [T], frames: &[[f32; 2]], channels: usize) {
	for (target, &[left, right]) in output.chunks_mut(channels.max(1)).zip(frames) {
		match target.len() {
			1 => target[0] = T::from_sample(0.5 * (left + right)),
			_ => {
				target[0] = T::from_sample(left);
				target[1] = T::from_sample(right);
				for extra in &mut target[2..] {
					*extra = T::from_sample(0.0);
				}
			}
		}
	}
}
