//! The water synthesiser: owns every layer model, advances their smoothed controls once per
//! 64-sample block, mixes them through the master bus and serves arbitrary output buffer sizes.
//! Used unchanged by the real-time device callback and by the offline capture.
//! Nothing here allocates after construction.

use super::control::SmoothedLayer;
use super::flow::{Impact, Lapping, Pour, Trickle, Turbulence};
use super::handoff::SharedControls;
use super::mixer::MasterBus;
use super::scene::{SoundScene, LAYER_COUNT};
use super::surf::{Bore, Breaking, SurfRoar};
use super::swash::{Backwash, Fizz, FoamPop, SwashHiss};
use super::LayerSynth;

/// Samples per control block (1.33 ms at 48 kHz).
pub const BLOCK_SAMPLES: usize = 64;
/// Preferred output rate.
pub const PREFERRED_SAMPLE_RATE: u32 = 48_000;
/// Time constant (s) of the per-layer meters.
const METER_TIME: f32 = 0.3;

pub struct WaterSynth {
	sample_rate: f32,
	layers: Vec<Box<dyn LayerSynth>>,
	smoothing: Vec<SmoothedLayer>,
	scene: SoundScene,
	master: MasterBus,
	layer_left: Vec<f32>,
	layer_right: Vec<f32>,
	mix_left: Vec<f32>,
	mix_right: Vec<f32>,
	/// Read position inside the last rendered block.
	cursor: usize,
	meters: [f32; LAYER_COUNT],
	peak: f32,
}

impl WaterSynth {
	pub fn new(sample_rate: f32) -> Self {
		let block = BLOCK_SAMPLES;
		// Order must match `scene::Layer`.
		let layers: Vec<Box<dyn LayerSynth>> = vec![
			Box::new(SurfRoar::new(sample_rate)),
			Box::new(Breaking::new(sample_rate, block)),
			Box::new(Bore::new(sample_rate, block)),
			Box::new(SwashHiss::new(sample_rate, block)),
			Box::new(Backwash::new(sample_rate, block)),
			Box::new(Fizz::new(sample_rate, block)),
			Box::new(FoamPop::new(sample_rate, block)),
			Box::new(Trickle::new(sample_rate, block)),
			Box::new(Pour::new(sample_rate, block)),
			Box::new(Turbulence::new(sample_rate, block)),
			Box::new(Impact::new(sample_rate, block)),
			Box::new(Lapping::new(sample_rate, block)),
		];
		debug_assert_eq!(layers.len(), LAYER_COUNT);

		Self {
			sample_rate,
			layers,
			smoothing: (0..LAYER_COUNT).map(|_| SmoothedLayer::default()).collect(),
			scene: SoundScene::default(),
			master: MasterBus::new(sample_rate),
			layer_left: vec![0.0; block],
			layer_right: vec![0.0; block],
			mix_left: vec![0.0; block],
			mix_right: vec![0.0; block],
			cursor: block,
			meters: [0.0; LAYER_COUNT],
			peak: 0.0,
		}
	}

	pub fn sample_rate(&self) -> f32 {
		self.sample_rate
	}

	/// New control targets; the layers glide towards them.
	pub fn set_scene(&mut self, scene: &SoundScene) {
		self.scene = *scene;
	}

	/// Fills an interleaved buffer of `channels` channels (stereo duplicated / truncated as needed).
	pub fn render(&mut self, output: &mut [f32], channels: usize, controls: &SharedControls) {
		let channels = channels.max(1);
		for frame in output.chunks_mut(channels) {
			if self.cursor >= BLOCK_SAMPLES {
				self.render_block(controls);
				self.cursor = 0;
			}
			let left = self.mix_left[self.cursor];
			let right = self.mix_right[self.cursor];
			self.cursor += 1;
			match frame.len() {
				1 => frame[0] = 0.5 * (left + right),
				_ => {
					frame[0] = left;
					frame[1] = right;
					for extra in &mut frame[2..] {
						*extra = 0.0;
					}
				}
			}
		}
	}

	fn render_block(&mut self, controls: &SharedControls) {
		self.mix_left.fill(0.0);
		self.mix_right.fill(0.0);
		let meter_rate = super::dsp::OnePole::coefficient(METER_TIME, self.sample_rate / BLOCK_SAMPLES as f32);

		for index in 0..LAYER_COUNT {
			let block = self.smoothing[index].advance(&self.scene.layers[index], BLOCK_SAMPLES, self.sample_rate);
			self.layer_left.fill(0.0);
			self.layer_right.fill(0.0);
			self.layers[index].render(&block, &mut self.layer_left, &mut self.layer_right);

			let mut power = 0.0;
			for sample in 0..BLOCK_SAMPLES {
				let (left, right) = (self.layer_left[sample], self.layer_right[sample]);
				power += left * left + right * right;
				self.mix_left[sample] += left;
				self.mix_right[sample] += right;
			}
			self.meters[index] += (power / BLOCK_SAMPLES as f32 - self.meters[index]) * meter_rate;
			controls.layer_meters[index].store(self.meters[index].sqrt());
		}

		let muted = controls.muted.load(std::sync::atomic::Ordering::Relaxed);
		let volume = if muted { 0.0 } else { controls.volume.load() };
		self.master.process(&mut self.mix_left, &mut self.mix_right, volume, self.scene.underwater);

		let block_peak = self.mix_left.iter().chain(&self.mix_right).fold(0.0f32, |peak, value| peak.max(value.abs()));
		self.peak = block_peak.max(self.peak * 0.995);
		controls.output_peak.store(self.peak);
		let limiter_gain = self.master.take_limiter_gain();
		controls.limiter_gain.store(limiter_gain);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::audio::scene::LayerControl;

	/// Synthesis must run far faster than real time, or the device callback starves.
	#[test]
	fn renders_faster_than_real_time() {
		let mut synth = WaterSynth::new(PREFERRED_SAMPLE_RATE as f32);
		let controls = SharedControls::new(1.0);
		let mut scene = SoundScene::default();
		for layer in scene.layers.iter_mut() {
			*layer = LayerControl { intensity: 50.0, level: 0.1, distance: 5.0, parameters: [1.0, 0.1], ..*layer };
			layer.image.coherent_left = 0.7;
			layer.image.coherent_right = 0.7;
			layer.image.diffuse_left = 0.5;
			layer.image.diffuse_right = 0.5;
			layer.image.sector_weights = [1.0 / layer.image.sector_weights.len() as f32; crate::audio::descriptors::SECTORS];
		}
		synth.set_scene(&scene);

		let seconds = 10.0;
		let mut buffer = vec![0.0f32; 480 * 2];
		let start = std::time::Instant::now();
		let mut worst = std::time::Duration::ZERO;
		for _ in 0..(seconds * 100.0) as usize {
			let chunk = std::time::Instant::now();
			synth.render(&mut buffer, 2, &controls);
			worst = worst.max(chunk.elapsed());
		}
		let elapsed = start.elapsed().as_secs_f64();
		println!("10 s of audio in {:.3} s ({:.1}% of real time), worst 10 ms chunk {:?}", elapsed, elapsed / seconds * 100.0, worst);
		assert!(elapsed < seconds * 0.25);
	}
}

#[cfg(test)]
mod layer_cost {
	use super::*;
	use crate::audio::scene::{LayerControl, LAYER_NAMES};

	/// Diagnostic: `cargo test --release layer_costs -- --ignored --nocapture`.
	#[test]
	#[ignore]
	fn layer_costs() {
		for active in 0..LAYER_COUNT {
			let mut synth = WaterSynth::new(PREFERRED_SAMPLE_RATE as f32);
			let controls = SharedControls::new(1.0);
			let mut scene = SoundScene::default();
			let layer = &mut scene.layers[active];
			*layer = LayerControl { intensity: 50.0, level: 0.1, distance: 5.0, parameters: [1.0, 0.1], ..*layer };
			layer.image.coherent_left = 0.7;
			layer.image.coherent_right = 0.7;
			layer.image.diffuse_left = 0.5;
			layer.image.diffuse_right = 0.5;
			layer.image.sector_weights = [1.0 / crate::audio::descriptors::SECTORS as f32; crate::audio::descriptors::SECTORS];
			synth.set_scene(&scene);
			let mut buffer = vec![0.0f32; 480 * 2];
			let start = std::time::Instant::now();
			for _ in 0..300 {
				synth.render(&mut buffer, 2, &controls);
			}
			println!("{:>12}: {:.1}% of real time", LAYER_NAMES[active], start.elapsed().as_secs_f64() / 3.0 * 100.0);
		}
	}
}
