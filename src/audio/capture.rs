//! Offline capture: renders the synthesiser in lock-step with the (deterministic, fixed-step)
//! simulation and writes the mix to a 16-bit stereo WAV, plus a CSV of the per-frame layer
//! intensities, target levels and measured layer RMS for analysis (`<file>.csv`).

use std::fmt::Write as _;
use std::io::Write as _;

use super::dsp::Rng;
use super::engine::{WaterSynth, PREFERRED_SAMPLE_RATE};
use super::handoff::SharedControls;
use super::scene::{SoundScene, LAYER_COUNT, LAYER_NAMES};

pub struct OfflineCapture {
	path: String,
	synth: WaterSynth,
	samples: Vec<f32>,
	target_frames: usize,
	/// Simulation time (s) to let pass before recording (spin-up of the swell).
	start_seconds: f32,
	elapsed_seconds: f32,
	/// Fractional sample carried between frames so the audio clock matches the frame clock.
	sample_debt: f64,
	log: String,
	finished: bool,
}

impl OfflineCapture {
	pub fn new(path: &str, seconds: f32, start_seconds: f32) -> Self {
		let sample_rate = PREFERRED_SAMPLE_RATE as f32;
		let mut log = String::from("time");
		for name in LAYER_NAMES {
			let column = name.replace(' ', "_");
			let _ = write!(log, ",{column}_intensity,{column}_level,{column}_rms");
		}
		log.push_str(",peak,limiter_gain\n");
		Self {
			path: path.to_string(),
			synth: WaterSynth::new(sample_rate),
			samples: Vec::with_capacity((seconds * sample_rate * 2.0) as usize + 4096),
			target_frames: (seconds * sample_rate) as usize,
			start_seconds,
			elapsed_seconds: 0.0,
			sample_debt: 0.0,
			log,
			finished: false,
		}
	}

	pub fn finished(&self) -> bool {
		self.finished
	}

	/// Advances the capture by one simulation frame of `frame_seconds`.
	pub fn advance(&mut self, scene: &SoundScene, frame_seconds: f32, controls: &SharedControls) {
		if self.finished {
			return;
		}
		self.elapsed_seconds += frame_seconds;
		if self.elapsed_seconds < self.start_seconds {
			return;
		}

		self.synth.set_scene(scene);
		self.sample_debt += frame_seconds as f64 * self.synth.sample_rate() as f64;
		let frames = self.sample_debt.floor() as usize;
		self.sample_debt -= frames as f64;
		let start = self.samples.len();
		self.samples.resize(start + frames * 2, 0.0);
		self.synth.render(&mut self.samples[start..], 2, controls);
		self.append_log(scene, controls);

		if self.samples.len() / 2 >= self.target_frames {
			self.samples.truncate(self.target_frames * 2);
			self.finished = true;
			if let Err(error) = self.write() {
				eprintln!("audio capture failed: {error}");
			}
		}
	}

	fn append_log(&mut self, scene: &SoundScene, controls: &SharedControls) {
		let time = self.samples.len() as f32 / 2.0 / self.synth.sample_rate();
		let _ = write!(self.log, "{time:.4}");
		for index in 0..LAYER_COUNT {
			let layer = &scene.layers[index];
			let rms = controls.layer_meters[index].load();
			let _ = write!(self.log, ",{:.6e},{:.6e},{:.6e}", layer.intensity, layer.level, rms);
		}
		let _ = writeln!(self.log, ",{:.5},{:.5}", controls.output_peak.load(), controls.limiter_gain.load());
	}

	fn write(&self) -> std::io::Result<()> {
		if let Some(parent) = std::path::Path::new(&self.path).parent() {
			std::fs::create_dir_all(parent).ok();
		}
		let mut file = std::io::BufWriter::new(std::fs::File::create(&self.path)?);
		file.write_all(&encode_wav(&self.samples, PREFERRED_SAMPLE_RATE))?;
		std::fs::write(format!("{}.csv", self.path.trim_end_matches(".wav")), &self.log)?;

		let peak = self.samples.iter().fold(0.0f32, |peak, value| peak.max(value.abs()));
		let power: f64 = self.samples.iter().map(|value| (*value as f64) * (*value as f64)).sum();
		let rms = (power / self.samples.len().max(1) as f64).sqrt() as f32;
		println!(
			"audio capture: {} ({:.1} s, peak {:.1} dBFS, rms {:.1} dBFS)",
			self.path,
			self.samples.len() as f32 / 2.0 / PREFERRED_SAMPLE_RATE as f32,
			20.0 * peak.max(1.0e-9).log10(),
			20.0 * rms.max(1.0e-9).log10()
		);
		Ok(())
	}
}

/// 16-bit PCM stereo WAV with triangular dither.
fn encode_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
	let data_bytes = samples.len() * 2;
	let mut bytes = Vec::with_capacity(44 + data_bytes);
	let channels: u16 = 2;
	bytes.extend_from_slice(b"RIFF");
	bytes.extend_from_slice(&(36 + data_bytes as u32).to_le_bytes());
	bytes.extend_from_slice(b"WAVEfmt ");
	bytes.extend_from_slice(&16u32.to_le_bytes());
	bytes.extend_from_slice(&1u16.to_le_bytes());
	bytes.extend_from_slice(&channels.to_le_bytes());
	bytes.extend_from_slice(&sample_rate.to_le_bytes());
	bytes.extend_from_slice(&(sample_rate * channels as u32 * 2).to_le_bytes());
	bytes.extend_from_slice(&(channels * 2).to_le_bytes());
	bytes.extend_from_slice(&16u16.to_le_bytes());
	bytes.extend_from_slice(b"data");
	bytes.extend_from_slice(&(data_bytes as u32).to_le_bytes());

	let mut rng = Rng::new(0x5a17);
	for &sample in samples {
		let dither = (rng.unit() - rng.unit()) / 32768.0;
		let value = ((sample + dither).clamp(-1.0, 1.0) * 32767.0).round() as i16;
		bytes.extend_from_slice(&value.to_le_bytes());
	}
	bytes
}
