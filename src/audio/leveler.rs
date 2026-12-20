//! Slow loudness leveler in front of the peak limiter.
//!
//! Storm and "big wave" breakers can be 10-15 dB louder than normal surf. Left to the peak limiter
//! alone, every breaker would be squashed with a fast release and audibly pump. The leveler is a
//! gentle RMS compressor instead: power detector with 80 ms attack / 1.5 s release, 3:1 ratio
//! above -20 dBFS RMS with a 6 dB soft knee, gain ramped per sample. Normal scenes sit below the
//! threshold and are untouched; huge surf is pulled down smoothly over a wave cycle, so the limiter
//! only has to catch single peaks.

use super::dsp::{Envelope, OnePole};

const THRESHOLD_DB: f32 = -20.0;
const RATIO: f32 = 3.0;
const KNEE_DB: f32 = 6.0;
const ATTACK_SECONDS: f32 = 0.08;
const RELEASE_SECONDS: f32 = 1.5;

pub struct Leveler {
	power: Envelope,
	gain: f32,
	/// Strongest gain reduction (linear) since the meter was last read.
	pub minimum_gain: f32,
}

impl Leveler {
	pub fn new() -> Self {
		Self { power: Envelope::default(), gain: 1.0, minimum_gain: 1.0 }
	}

	/// Static gain curve: reduction (dB, <= 0) for an input level (dB).
	fn reduction(level: f32) -> f32 {
		let over = level - THRESHOLD_DB;
		let slope = 1.0 / RATIO - 1.0;
		if over <= -0.5 * KNEE_DB {
			0.0
		} else if over >= 0.5 * KNEE_DB {
			slope * over
		} else {
			let knee = over + 0.5 * KNEE_DB;
			slope * knee * knee / (2.0 * KNEE_DB)
		}
	}

	/// Levels one stereo block in place.
	pub fn process(&mut self, left: &mut [f32], right: &mut [f32], sample_rate: f32) {
		let count = left.len();
		let block_rate = sample_rate / count as f32;
		let block_power = left.iter().chain(right.iter()).map(|value| value * value).sum::<f32>() / count as f32 * 0.5;
		let power = self.power.follow(
			block_power,
			OnePole::coefficient(ATTACK_SECONDS, block_rate),
			OnePole::coefficient(RELEASE_SECONDS, block_rate),
		);
		let level = 10.0 * power.max(1.0e-12).log10();
		let target = 10.0f32.powf(Self::reduction(level) / 20.0);

		let start = self.gain;
		let step = (target - start) / count as f32;
		for index in 0..count {
			let gain = start + step * (index as f32 + 1.0);
			left[index] *= gain;
			right[index] *= gain;
		}
		self.gain = target;
		self.minimum_gain = self.minimum_gain.min(target);
	}
}
