//! Master bus: loudness leveler (leveler.rs), ambience, underwater muffling, volume and a
//! look-ahead peak limiter.
//!
//! Ambience: an open beach has almost no reverberation, only the ground reflection and faint
//! scattering from dunes and vegetation. A small 4-line feedback delay network (Hadamard mixing,
//! 31-53 ms lines, about 0.6 s decay, damped above 4.5 kHz) at a low send gives that sense of space
//! and gently decorrelates the left and right channels.
//!
//! Underwater: when the listener's ears are under water, air-borne high frequencies are blocked
//! at the surface; a smoothed two-pole low pass sweeps down to 450 Hz.
//!
//! Limiter: 1.5 ms look-ahead, instant attack on the detected peak, 150 ms release, ceiling
//! -1 dBFS, followed by a soft clipper that only ever touches samples above the ceiling.

use super::dsp::{OnePole, Svf, SvfCoefficients};
use super::leveler::Leveler;

const LINE_SECONDS: [f32; 4] = [0.0311, 0.0373, 0.0437, 0.0529];
const DECAY_SECONDS: f32 = 0.6;
const AMBIENCE_SEND: f32 = 0.16;
const DAMPING_CUTOFF: f32 = 4500.0;
const CEILING: f32 = 0.891;
const LOOKAHEAD_SECONDS: f32 = 0.0015;
const RELEASE_SECONDS: f32 = 0.15;
const UNDERWATER_CUTOFF: f32 = 450.0;
const VOLUME_TIME: f32 = 0.05;
/// Mix trim (-3 dB) so a listener in the swash at unit volume lands near -18 LUFS.
const MIX_TRIM: f32 = 0.7;

struct Ambience {
	lines: [Vec<f32>; 4],
	positions: [usize; 4],
	feedback: [f32; 4],
	damping: [OnePole; 4],
	damping_coefficient: f32,
}

impl Ambience {
	fn new(sample_rate: f32) -> Self {
		let lines = LINE_SECONDS.map(|seconds| vec![0.0; (seconds * sample_rate) as usize]);
		// Gain per pass so that the network decays by 60 dB after DECAY_SECONDS.
		let feedback = LINE_SECONDS.map(|seconds| 10.0f32.powf(-3.0 * seconds / DECAY_SECONDS));
		Self {
			lines,
			positions: [0; 4],
			feedback,
			damping: [OnePole::default(); 4],
			damping_coefficient: OnePole::cutoff_coefficient(DAMPING_CUTOFF, sample_rate),
		}
	}

	fn process(&mut self, input: f32) -> (f32, f32) {
		let mut outputs = [0.0; 4];
		for (line, output) in outputs.iter_mut().enumerate() {
			*output = self.lines[line][self.positions[line]];
		}
		// Orthogonal Hadamard mixing keeps the network lossless before the per-line gains.
		let [a, b, c, d] = outputs;
		let mixed = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d].map(|value| 0.5 * value);
		for line in 0..4 {
			let damped = self.damping[line].step(mixed[line], self.damping_coefficient);
			let length = self.lines[line].len();
			self.lines[line][self.positions[line]] = input + damped * self.feedback[line];
			self.positions[line] = (self.positions[line] + 1) % length;
		}
		(0.5 * (a + c), 0.5 * (b + d))
	}
}

struct Limiter {
	delay_left: Vec<f32>,
	delay_right: Vec<f32>,
	position: usize,
	envelope: f32,
	release: f32,
	/// Gain smoothed so that it settles within the look-ahead window (no stepped gain changes).
	smoothed_gain: f32,
	attack: f32,
	/// Smallest gain applied since the last meter read.
	pub minimum_gain: f32,
}

impl Limiter {
	fn new(sample_rate: f32) -> Self {
		let length = (LOOKAHEAD_SECONDS * sample_rate).max(1.0) as usize;
		Self {
			delay_left: vec![0.0; length],
			delay_right: vec![0.0; length],
			position: 0,
			envelope: 0.0,
			release: (-1.0 / (RELEASE_SECONDS * sample_rate)).exp(),
			smoothed_gain: 1.0,
			attack: 1.0 - (-4.0 / length as f32).exp(),
			minimum_gain: 1.0,
		}
	}

	fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
		let peak = left.abs().max(right.abs());
		self.envelope = if peak > self.envelope { peak } else { peak + (self.envelope - peak) * self.release };
		let target = if self.envelope > CEILING { CEILING / self.envelope } else { 1.0 };
		self.smoothed_gain = if target < self.smoothed_gain {
			self.smoothed_gain + (target - self.smoothed_gain) * self.attack
		} else {
			target
		};
		let gain = self.smoothed_gain;
		self.minimum_gain = self.minimum_gain.min(gain);

		let delayed_left = std::mem::replace(&mut self.delay_left[self.position], left);
		let delayed_right = std::mem::replace(&mut self.delay_right[self.position], right);
		self.position = (self.position + 1) % self.delay_left.len();
		(soft_clip(delayed_left * gain), soft_clip(delayed_right * gain))
	}
}

/// Identity below the ceiling, smooth saturation towards 1.0 above it.
fn soft_clip(value: f32) -> f32 {
	let magnitude = value.abs();
	if magnitude <= CEILING {
		return value;
	}
	let headroom = 1.0 - CEILING;
	let excess = (magnitude - CEILING) / headroom;
	value.signum() * (CEILING + headroom * excess.tanh())
}

pub struct MasterBus {
	sample_rate: f32,
	leveler: Leveler,
	ambience: Ambience,
	limiter: Limiter,
	dc_left: Svf,
	dc_right: Svf,
	dc: SvfCoefficients,
	muffle_left: [Svf; 2],
	muffle_right: [Svf; 2],
	underwater: OnePole,
	volume: OnePole,
}

impl MasterBus {
	pub fn new(sample_rate: f32) -> Self {
		Self {
			sample_rate,
			leveler: Leveler::new(),
			ambience: Ambience::new(sample_rate),
			limiter: Limiter::new(sample_rate),
			dc_left: Svf::default(),
			dc_right: Svf::default(),
			dc: SvfCoefficients::new(20.0, 0.707, sample_rate),
			muffle_left: [Svf::default(); 2],
			muffle_right: [Svf::default(); 2],
			underwater: OnePole::default(),
			volume: OnePole::default(),
		}
	}

	/// Processes the summed layers in place. `volume` is the target master gain (0 when muted).
	pub fn process(&mut self, left: &mut [f32], right: &mut [f32], volume: f32, underwater: f32) {
		self.leveler.process(left, right, self.sample_rate);
		let count = left.len();
		let block_rate = self.sample_rate / count as f32;
		let muffle = self.underwater.step(underwater, OnePole::coefficient(0.08, block_rate));
		let cutoff = 20_000.0 * (UNDERWATER_CUTOFF / 20_000.0f32).powf(muffle);
		let muffle_coefficients = SvfCoefficients::new(cutoff, 0.707, self.sample_rate);
		let volume_start = self.volume.value;
		let volume_end = self.volume.step(volume * MIX_TRIM, OnePole::coefficient(VOLUME_TIME, block_rate));

		for index in 0..count {
			let mut sample_left = self.dc_left.high(left[index], &self.dc);
			let mut sample_right = self.dc_right.high(right[index], &self.dc);
			let (wet_left, wet_right) = self.ambience.process(0.5 * (sample_left + sample_right) * AMBIENCE_SEND);
			sample_left += wet_left;
			sample_right += wet_right;
			if muffle > 0.01 {
				for stage in 0..2 {
					sample_left = self.muffle_left[stage].low(sample_left, &muffle_coefficients);
					sample_right = self.muffle_right[stage].low(sample_right, &muffle_coefficients);
				}
			}

			let gain = volume_start + (volume_end - volume_start) * (index as f32 + 1.0) / count as f32;
			let (limited_left, limited_right) = self.limiter.process(sample_left * gain, sample_right * gain);
			left[index] = limited_left;
			right[index] = limited_right;
		}
	}

	/// Strongest total gain reduction of leveler and limiter since the previous call (1 = none).
	pub fn take_limiter_gain(&mut self) -> f32 {
		let leveler = std::mem::replace(&mut self.leveler.minimum_gain, 1.0);
		leveler * std::mem::replace(&mut self.limiter.minimum_gain, 1.0)
	}
}
