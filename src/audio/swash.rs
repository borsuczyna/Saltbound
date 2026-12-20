//! Swash-zone sounds: sheet flow hissing over sand, backwash draining down the beach face, the
//! fizz of air escaping freshly drained sand, and foam bubbles bursting.
//!
//! Swash hiss: a thin, fast sheet of water over a rough sand bed is a broadband turbulent source
//! weighted towards high frequencies (small eddies at the bed, sand grains rolling). White noise
//! high-passed at 1.8 kHz with a fast 30 Hz shimmer, plus "sand ticks": very short clicks of
//! 3-9 kHz (0.2-0.4 ms) at up to 1500 per second, the saltating grains.
//!
//! Backwash: the receding sheet drains down the slope dragging shell grit and coarse sand. A
//! drain hiss (band 2.5 kHz) and a gravelly rattle of irregular clicks between 1.2 and 4 kHz with
//! widely varying strength.
//!
//! Fizz: as the swash sinks into the sand, air trapped between the grains escapes as countless
//! micro-bubbles of 0.15-0.6 mm (Minnaert 5-20 kHz, decaying within a millisecond). Rendered as a
//! dense, irregular crackle of such clicks plus a faint 4 kHz+ hiss. It keeps going for a second or
//! two after the water has gone, because the analysis reads the solver's "recent wash" memory.
//!
//! Foam pops: surface foam cells bursting. Sparse clicks from 0.5-3 mm bubbles with three times the
//! damping of a free bubble (the film ruptures), random strength.

use super::bubbles::{bubble_damping, grain_energy, minnaert_frequency, GrainKind};
use super::control::{GrainBus, LayerBlock, Modulator};
use super::dsp::{NoiseColor, Rng};
use super::events::{EventStream, GrainProposal};
use super::noise_bed::{BedShape, NoiseBed};
use super::LayerSynth;

/// Short damped click with a log-uniform frequency and decay.
fn click(rng: &mut Rng, frequency: (f32, f32), decay: (f32, f32), strength: (f32, f32)) -> GrainProposal {
	let decay_rate = rng.log_range(decay.0, decay.1);
	GrainProposal {
		kind: GrainKind::Sine { frequency: rng.log_range(frequency.0, frequency.1), decay_rate, chirp: 0.0 },
		relative_amplitude: rng.log_range(strength.0, strength.1),
		energy: grain_energy(decay_rate, true),
	}
}

pub struct SwashHiss {
	hiss: NoiseBed,
	shimmer: Modulator,
	modulation: Vec<f32>,
	ticks: EventStream,
	grains: GrainBus,
}

impl SwashHiss {
	const FULL_LEVEL: f32 = 0.04;
	const MAX_TICK_RATE: f32 = 1500.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let hiss = BedShape { high_pass: 1800.0, band_centre: 0.0, band_q: 0.7, low_pass: 14_000.0 };
		Self {
			hiss: NoiseBed::new(41, NoiseColor::White, &hiss, sample_rate),
			shimmer: Modulator::new(42),
			modulation: vec![1.0; block_samples],
			ticks: EventStream::new(43, 0.2),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for SwashHiss {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let block_rate = block.sample_rate / block.block_samples as f32;
		let modulation = &mut self.modulation[..block.block_samples];
		self.shimmer.fill(30.0, 0.25, block_rate, modulation);
		let hiss = BedShape {
			high_pass: 1800.0 - 600.0 * activity,
			band_centre: 0.0,
			band_q: 0.7,
			low_pass: block.air_cutoff.min(9000.0 + 5000.0 * activity),
		};
		let (start, end) = block.gains(0.9);
		self.hiss.render(&hiss, &start, &end, Some(modulation), left, right);

		self.ticks.emit(Self::MAX_TICK_RATE * activity, 0.4 * block.level, block, &mut self.grains.pool, |rng| {
			click(rng, (3000.0, 9000.0), (2500.0, 5000.0), (0.3, 1.0))
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}

pub struct Backwash {
	drain: NoiseBed,
	rattle: EventStream,
	grains: GrainBus,
}

impl Backwash {
	const FULL_LEVEL: f32 = 0.03;
	const MAX_RATTLE_RATE: f32 = 600.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let drain = BedShape { high_pass: 1200.0, band_centre: 2500.0, band_q: 0.5, low_pass: 10_000.0 };
		Self {
			drain: NoiseBed::new(51, NoiseColor::White, &drain, sample_rate),
			rattle: EventStream::new(52, 0.2),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Backwash {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let drain = BedShape {
			high_pass: 1200.0,
			band_centre: 2500.0,
			band_q: 0.5,
			low_pass: block.air_cutoff.min(10_000.0),
		};
		let (start, end) = block.gains(0.7);
		self.drain.render(&drain, &start, &end, None, left, right);

		self.rattle.emit(Self::MAX_RATTLE_RATE * activity, 0.7 * block.level, block, &mut self.grains.pool, |rng| {
			click(rng, (1200.0, 4000.0), (600.0, 1500.0), (0.15, 1.5))
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}

pub struct Fizz {
	hiss: NoiseBed,
	crackle: EventStream,
	grains: GrainBus,
}

impl Fizz {
	const FULL_LEVEL: f32 = 0.02;
	const MAX_CRACKLE_RATE: f32 = 4000.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let hiss = BedShape { high_pass: 4000.0, band_centre: 0.0, band_q: 0.7, low_pass: 16_000.0 };
		Self {
			hiss: NoiseBed::new(61, NoiseColor::White, &hiss, sample_rate),
			crackle: EventStream::new(62, 0.25),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Fizz {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let hiss = BedShape { high_pass: 4000.0, band_centre: 0.0, band_q: 0.7, low_pass: block.air_cutoff.min(16_000.0) };
		let (start, end) = block.gains(0.3);
		self.hiss.render(&hiss, &start, &end, None, left, right);

		let nyquist_guard = 0.42 * block.sample_rate;
		self.crackle.emit(Self::MAX_CRACKLE_RATE * activity, 0.95 * block.level, block, &mut self.grains.pool, |rng| {
			let radius = rng.power_law(0.000_15, 0.000_6, 2.0);
			let frequency = minnaert_frequency(radius).min(nyquist_guard);
			let decay_rate = bubble_damping(frequency).min(9000.0);
			GrainProposal {
				kind: GrainKind::Sine { frequency, decay_rate, chirp: 0.0 },
				relative_amplitude: rng.log_range(0.1, 1.0),
				energy: grain_energy(decay_rate, true),
			}
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}

pub struct FoamPop {
	pops: EventStream,
	grains: GrainBus,
}

impl FoamPop {
	const FULL_LEVEL: f32 = 0.02;
	const MAX_POP_RATE: f32 = 500.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		Self { pops: EventStream::new(71, 0.25), grains: GrainBus::new(sample_rate, block_samples) }
	}
}

impl LayerSynth for FoamPop {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		self.pops.emit(Self::MAX_POP_RATE * activity, block.level, block, &mut self.grains.pool, |rng| {
			let radius = rng.power_law(0.0005, 0.003, 2.5);
			let frequency = minnaert_frequency(radius);
			let decay_rate = 3.0 * bubble_damping(frequency);
			GrainProposal {
				kind: GrainKind::Sine { frequency, decay_rate, chirp: 0.0 },
				relative_amplitude: rng.log_range(0.2, 1.0),
				energy: grain_energy(decay_rate, true),
			}
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}
