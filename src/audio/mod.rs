//! Procedural, simulation-driven water audio (see docs/audio.md).
//!
//! Data flow per frame:
//!   GPU `acoustic_analysis.comp` -> descriptor bins (readback, 2 frames latency)
//!   -> `AcousticField` (decode) -> `SoundScene` (per-layer level, stereo image, tone)
//!   -> triple buffer -> audio thread `WaterSynth` (12 layer models, master bus) -> device.
//! The offline capture runs the same `WaterSynth` in lock-step with the fixed-step simulation.

pub mod descriptors;

mod bubbles;
mod capture;
mod control;
mod dsp;
mod engine;
mod events;
mod flow;
mod handoff;
mod leveler;
mod mixer;
mod noise_bed;
mod output;
mod ring;
mod scene;
mod spatial;
mod surf;
mod swash;
mod synthesis_thread;

use std::sync::atomic::Ordering;
use std::sync::Arc;

use glam::Vec2;

use crate::renderer::AcousticReadback;
use capture::OfflineCapture;
use control::LayerBlock;
use descriptors::AcousticField;
use handoff::{triple_buffer, SharedControls, TripleWriter};
use output::OutputDevice;
pub use scene::{LAYER_COUNT, LAYER_NAMES};
use scene::SoundScene;

/// One synthesis model, rendered block by block into a stereo buffer (added, not overwritten).
pub trait LayerSynth: Send {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]);
}

/// User-facing audio settings (edited in the panel).
#[derive(Clone, Copy)]
pub struct AudioSettings {
	pub volume: f32,
	pub muted: bool,
}

impl Default for AudioSettings {
	fn default() -> Self {
		Self { volume: 0.8, muted: false }
	}
}

/// How the game produces sound.
pub enum AudioMode {
	/// Real-time output on the default device.
	Device,
	/// Deterministic offline render to a WAV file.
	Capture { path: String, seconds: f32, start_seconds: f32 },
	/// No audio at all (`--no-audio`).
	Off,
}

/// Levels shown in the panel.
pub struct AudioMeters {
	pub layers: [f32; LAYER_COUNT],
	pub peak: f32,
	pub limiter_gain: f32,
	/// Gaps in the output since start (render-ahead ring ran dry).
	pub underruns: u32,
	pub active: bool,
}

enum Backend {
	Device { writer: TripleWriter<SoundScene>, _device: OutputDevice },
	Capture(Box<OfflineCapture>),
	Silent,
}

pub struct AudioSystem {
	controls: Arc<SharedControls>,
	backend: Backend,
	scene: SoundScene,
	/// Developer trace of the descriptor (`SALTBOUND_AUDIO_TRACE=1`), printed once per second.
	trace: bool,
	frames: u32,
}

impl AudioSystem {
	pub fn new(mode: AudioMode) -> Self {
		let settings = AudioSettings::default();
		let controls = Arc::new(SharedControls::new(settings.volume));
		let backend = match mode {
			AudioMode::Device => {
				let (writer, reader) = triple_buffer(SoundScene::default());
				match OutputDevice::start(reader, controls.clone()) {
					Some(device) => Backend::Device { writer, _device: device },
					None => Backend::Silent,
				}
			}
			AudioMode::Capture { path, seconds, start_seconds } => {
				// Captures are calibrated at unit volume, independent of the user setting.
				controls.volume.store(1.0);
				Backend::Capture(Box::new(OfflineCapture::new(&path, seconds, start_seconds)))
			}
			AudioMode::Off => Backend::Silent,
		};

		let trace = std::env::var("SALTBOUND_AUDIO_TRACE").map(|value| value != "0").unwrap_or(false);
		Self { controls, backend, scene: SoundScene::default(), trace, frames: 0 }
	}

	/// Feeds one frame: a new descriptor (if the GPU delivered one), the listener's horizontal
	/// facing and whether the ears are under water.
	pub fn update(
		&mut self,
		acoustics: Option<&AcousticReadback>,
		forward: Vec2,
		underwater: bool,
		frame_seconds: f32,
		settings: &AudioSettings,
	) {
		if let Some(readback) = acoustics {
			let field = AcousticField::decode(&readback.bins);
			self.scene = SoundScene::from_field(&field, forward, underwater);
			if self.trace && self.frames % 60 == 0 {
				println!("audio frame {} listener {:.1?} facing {:.2?}\n{}", self.frames, readback.listener, forward, SoundScene::trace(&field));
			}
		}
		self.frames += 1;

		match &mut self.backend {
			Backend::Device { writer, .. } => {
				self.controls.volume.store(settings.volume);
				self.controls.muted.store(settings.muted, Ordering::Relaxed);
				writer.publish(self.scene);
			}
			Backend::Capture(capture) => capture.advance(&self.scene, frame_seconds, &self.controls),
			Backend::Silent => {}
		}
	}

	/// True once an offline capture has written its file.
	pub fn capture_finished(&self) -> bool {
		matches!(&self.backend, Backend::Capture(capture) if capture.finished())
	}

	pub fn meters(&self) -> AudioMeters {
		AudioMeters {
			layers: std::array::from_fn(|index| self.controls.layer_meters[index].load()),
			peak: self.controls.output_peak.load(),
			limiter_gain: self.controls.limiter_gain.load(),
			underruns: self.controls.underruns.load(std::sync::atomic::Ordering::Relaxed),
			active: !matches!(self.backend, Backend::Silent),
		}
	}
}
