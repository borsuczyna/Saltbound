//! Granular synthesis of discrete acoustic events: bubbles, pops, clicks and splash bursts.
//!
//! Bubble model (Minnaert 1933, van den Doel 2005 "Physically based models for liquid sounds"):
//! a freshly formed or pinched-off air bubble of radius a rings as a damped sinusoid at the
//! Minnaert frequency f0 = 3.26 / a (Hz, a in metres; 1 mm -> 3.3 kHz). Its amplitude decays at
//! d = 0.043 f0 + 0.0014 f0^1.5 (1/s, viscous + thermal + radiation losses) and its pitch rises as
//! it nears the surface, f(t) = f0 (1 + sigma t) with sigma = xi d (xi ~ 0.1 for brook bubbles,
//! ~0 for bubbles deep in a breaker). Radii follow power laws p(a) ~ a^-gamma per process.
//!
//! Click: the same damped sinusoid without chirp and with a very short decay (foam bubble bursts,
//! micro-bubbles escaping drained sand, sand grains ticking).
//!
//! Burst: white noise through a resonant band pass with an attack / exponential decay envelope
//! (a slap of water against a wall or a rock, a lapping wavelet hitting the sand).
//!
//! All grains live in one fixed pool; when it is full the quietest grain is replaced.

use super::dsp::{fast_sine, Rng, Svf, SvfCoefficients};

const POOL_SIZE: usize = 384;
const ATTACK_SAMPLES: f32 = 12.0;
/// Grains end when their envelope falls below this ...
const SILENCE: f32 = 1.0e-4;
/// ... or their absolute amplitude below about -100 dBFS (quiet grains die much earlier).
const INAUDIBLE_AMPLITUDE: f32 = 1.0e-5;

/// Minnaert resonance (Hz) of a bubble of radius `radius` metres.
pub fn minnaert_frequency(radius: f32) -> f32 {
	3.26 / radius.max(1.0e-5)
}

/// Amplitude decay rate (1/s) of a bubble ringing at `frequency`.
pub fn bubble_damping(frequency: f32) -> f32 {
	0.043 * frequency + 0.0014 * frequency.powf(1.5)
}

#[derive(Clone, Copy)]
enum GrainVoice {
	Sine { phase: f32, increment: f32, chirp: f32 },
	Burst { filter: Svf, coefficients: SvfCoefficients, rng: Rng },
}

#[derive(Clone, Copy)]
struct Grain {
	voice: GrainVoice,
	amplitude: f32,
	envelope: f32,
	decay: f32,
	attack: f32,
	attack_step: f32,
	left: f32,
	right: f32,
	/// Samples to wait before the grain starts (sub-block onset timing).
	delay: u32,
}

/// Description of a grain to start.
pub struct GrainSpec {
	pub kind: GrainKind,
	/// Peak amplitude.
	pub amplitude: f32,
	pub pan_left: f32,
	pub pan_right: f32,
	/// Onset offset in samples from the start of the next rendered block.
	pub delay: u32,
}

pub enum GrainKind {
	/// Damped sinusoid; `chirp` is sigma (1/s).
	Sine { frequency: f32, decay_rate: f32, chirp: f32 },
	/// Resonant noise burst; `attack` and `decay_rate` in seconds and 1/s.
	Burst { centre: f32, q: f32, attack: f32, decay_rate: f32, seed: u32 },
}

pub struct GrainPool {
	grains: Vec<Grain>,
	sample_rate: f32,
}

impl GrainPool {
	pub fn new(sample_rate: f32) -> Self {
		Self { grains: Vec::with_capacity(POOL_SIZE), sample_rate }
	}

	pub fn active(&self) -> usize {
		self.grains.len()
	}

	pub fn spawn(&mut self, spec: GrainSpec) {
		let sample_rate = self.sample_rate;
		let (voice, decay_rate, attack_samples) = match spec.kind {
			GrainKind::Sine { frequency, decay_rate, chirp } => {
				let frequency = frequency.min(0.45 * sample_rate);
				let increment = frequency / sample_rate;
				// Phase increment grows linearly in time: f(t) = f0 (1 + sigma t).
				let chirp_per_sample = increment * chirp / sample_rate;
				(GrainVoice::Sine { phase: 0.0, increment, chirp: chirp_per_sample }, decay_rate, ATTACK_SAMPLES.min(sample_rate / frequency * 0.25 + 1.0))
			}
			GrainKind::Burst { centre, q, attack, decay_rate, seed } => (
				GrainVoice::Burst {
					filter: Svf::default(),
					coefficients: SvfCoefficients::new(centre, q, sample_rate),
					rng: Rng::new(seed),
				},
				decay_rate,
				(attack * sample_rate).max(1.0),
			),
		};
		let grain = Grain {
			voice,
			amplitude: spec.amplitude,
			envelope: 1.0,
			decay: (-decay_rate / sample_rate).exp(),
			attack: 0.0,
			attack_step: 1.0 / attack_samples,
			left: spec.pan_left,
			right: spec.pan_right,
			delay: spec.delay,
		};

		if self.grains.len() < POOL_SIZE {
			self.grains.push(grain);
			return;
		}
		let quietest = self
			.grains
			.iter()
			.enumerate()
			.min_by(|a, b| (a.1.amplitude * a.1.envelope).total_cmp(&(b.1.amplitude * b.1.envelope)))
			.map(|(index, _)| index)
			.unwrap_or(0);
		self.grains[quietest] = grain;
	}

	/// Adds every active grain into the stereo block and retires finished ones.
	pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
		let block = left.len().min(right.len());
		let mut index = 0;
		while index < self.grains.len() {
			let grain = &mut self.grains[index];
			// Sub-block onset: skip the samples before the grain starts.
			let start = (grain.delay as usize).min(block);
			grain.delay -= start as u32;
			let (left, right) = (&mut left[start..block], &mut right[start..block]);

			// One loop per voice kind keeps the per-sample path free of branches.
			match &mut grain.voice {
				GrainVoice::Sine { phase, increment, chirp } => {
					for (out_left, out_right) in left.iter_mut().zip(right.iter_mut()) {
						let raw = fast_sine(*phase);
						*phase += *increment;
						*increment += *chirp;
						*phase -= phase.floor();
						grain.attack = (grain.attack + grain.attack_step).min(1.0);
						let sample = raw * grain.amplitude * grain.envelope * grain.attack;
						grain.envelope *= grain.decay;
						*out_left += sample * grain.left;
						*out_right += sample * grain.right;
					}
				}
				GrainVoice::Burst { filter, coefficients, rng } => {
					for (out_left, out_right) in left.iter_mut().zip(right.iter_mut()) {
						let raw = filter.band(rng.bipolar(), coefficients);
						grain.attack = (grain.attack + grain.attack_step).min(1.0);
						let sample = raw * grain.amplitude * grain.envelope * grain.attack;
						grain.envelope *= grain.decay;
						*out_left += sample * grain.left;
						*out_right += sample * grain.right;
					}
				}
			}

			let inaudible = grain.envelope < SILENCE || grain.amplitude * grain.envelope < INAUDIBLE_AMPLITUDE;
			let aliasing = matches!(grain.voice, GrainVoice::Sine { increment, .. } if increment >= 0.48);
			if grain.delay == 0 && (inaudible || aliasing) {
				self.grains.swap_remove(index);
			} else {
				index += 1;
			}
		}
	}
}

/// Mean energy (integral of the squared unit-amplitude waveform, in seconds) of a grain with the
/// given decay rate. Sines carry half the energy of a noise burst of equal envelope.
pub fn grain_energy(decay_rate: f32, sine: bool) -> f32 {
	let envelope_energy = 1.0 / (2.0 * decay_rate.max(1.0));
	if sine {
		0.5 * envelope_energy
	} else {
		// A normalised band pass of white noise keeps roughly a third of its power.
		0.33 * envelope_energy
	}
}
