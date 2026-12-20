//! Breaking-wave sounds: distant surf roar, nearby breakers and the bore rushing up the beach.
//!
//! Breaking waves are loud because they entrain air: the plunging lip and the turbulent roller
//! inject clouds of bubbles that ring at their Minnaert frequencies while the collapsing water
//! mass thumps at very low frequency (Deane 1997; Means and Heitmeyer 2002).
//!
//! Surf roar (far field, rings beyond 20 m): pink noise, mostly below 1-2 kHz, with a brown-noise
//! rumble. Many breakers along the shore at different distances add incoherently; air absorption
//! removes the hiss, leaving the familiar roar. Its envelope comes straight from the simulation, so
//! sets of waves swell and fade.
//!
//! Breaking (near field): a low rumble (brown noise < 160 Hz, the impact of the plunging mass),
//! a "crash" band of pink noise centred 0.7-1.6 kHz that brightens with intensity and seethes with
//! a 12 Hz random modulation (the roller), and a dense cloud of Minnaert bubbles with radii
//! 0.6-8 mm following p(a) ~ a^-2 (mostly 0.5-5 kHz, almost no chirp, deep bubbles).
//!
//! Bore: the turbulent front of a broken wave running up the sand. Brighter, frothier noise
//! (band 1-1.6 kHz, 15 Hz modulation) plus small bubbles (0.3-3 mm) popping into the front.

use super::bubbles::{bubble_damping, grain_energy, minnaert_frequency, GrainKind};
use super::control::{GrainBus, LayerBlock, Modulator};
use super::dsp::NoiseColor;
use super::events::{EventStream, GrainProposal};
use super::noise_bed::{BedShape, NoiseBed};
use super::LayerSynth;

/// Damped Minnaert bubble with a radius drawn from a power law.
pub fn bubble_proposal(
	rng: &mut super::dsp::Rng,
	radius_range: (f32, f32),
	exponent: f32,
	chirp_ratio: f32,
	loudness_exponent: f32,
) -> GrainProposal {
	let radius = rng.power_law(radius_range.0, radius_range.1, exponent);
	let frequency = minnaert_frequency(radius);
	let decay_rate = bubble_damping(frequency);
	GrainProposal {
		kind: GrainKind::Sine { frequency, decay_rate, chirp: chirp_ratio * decay_rate },
		relative_amplitude: (radius / 0.001).powf(loudness_exponent) * rng.range(0.5, 1.0),
		energy: grain_energy(decay_rate, true),
	}
}

pub struct SurfRoar {
	roar: NoiseBed,
	rumble: NoiseBed,
}

impl SurfRoar {
	const RUMBLE: BedShape = BedShape { high_pass: 25.0, band_centre: 0.0, band_q: 0.7, low_pass: 300.0 };

	pub fn new(sample_rate: f32) -> Self {
		let reference = BedShape { high_pass: 35.0, band_centre: 0.0, band_q: 0.7, low_pass: 1500.0 };
		Self {
			roar: NoiseBed::new(11, NoiseColor::Pink, &reference, sample_rate),
			rumble: NoiseBed::new(12, NoiseColor::Brown, &Self::RUMBLE, sample_rate),
		}
	}
}

impl LayerSynth for SurfRoar {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let roar = BedShape { high_pass: 35.0, band_centre: 0.0, band_q: 0.7, low_pass: block.air_cutoff.min(1800.0) };
		let (start, end) = block.gains(0.95);
		self.roar.render(&roar, &start, &end, None, left, right);
		let (start, end) = block.gains(0.35);
		self.rumble.render(&Self::RUMBLE, &start, &end, None, left, right);
	}
}

pub struct Breaking {
	rumble: NoiseBed,
	crash: NoiseBed,
	seethe: Modulator,
	modulation: Vec<f32>,
	bubbles: EventStream,
	grains: GrainBus,
}

impl Breaking {
	const RUMBLE: BedShape = BedShape { high_pass: 30.0, band_centre: 0.0, band_q: 0.7, low_pass: 320.0 };
	/// Reference level at which the breaker sounds "fully developed".
	const FULL_LEVEL: f32 = 0.08;
	const MAX_BUBBLE_RATE: f32 = 2200.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let crash = BedShape { high_pass: 180.0, band_centre: 1000.0, band_q: 0.6, low_pass: 9000.0 };
		Self {
			rumble: NoiseBed::new(21, NoiseColor::Brown, &Self::RUMBLE, sample_rate),
			crash: NoiseBed::new(22, NoiseColor::Pink, &crash, sample_rate),
			seethe: Modulator::new(23),
			modulation: vec![1.0; block_samples],
			bubbles: EventStream::new(24, 0.12),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Breaking {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let (start, end) = block.gains(0.45);
		self.rumble.render(&Self::RUMBLE, &start, &end, None, left, right);

		let block_rate = block.sample_rate / block.block_samples as f32;
		let modulation = &mut self.modulation[..block.block_samples];
		self.seethe.fill(12.0, 0.35, block_rate, modulation);
		let crash = BedShape {
			high_pass: 180.0,
			band_centre: 450.0 + 650.0 * activity,
			band_q: 0.6,
			low_pass: block.air_cutoff.min(9000.0),
		};
		let (start, end) = block.gains(0.8);
		self.crash.render(&crash, &start, &end, Some(modulation), left, right);

		let rate = Self::MAX_BUBBLE_RATE * activity;
		self.bubbles.emit(rate, 0.45 * block.level, block, &mut self.grains.pool, |rng| {
			bubble_proposal(rng, (0.0006, 0.008), 2.0, 0.02, 1.0)
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}

pub struct Bore {
	rush: NoiseBed,
	froth: Modulator,
	modulation: Vec<f32>,
	bubbles: EventStream,
	grains: GrainBus,
}

impl Bore {
	const FULL_LEVEL: f32 = 0.05;
	const MAX_BUBBLE_RATE: f32 = 900.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let rush = BedShape { high_pass: 300.0, band_centre: 1300.0, band_q: 0.7, low_pass: 12_000.0 };
		Self {
			rush: NoiseBed::new(31, NoiseColor::Pink, &rush, sample_rate),
			froth: Modulator::new(32),
			modulation: vec![1.0; block_samples],
			bubbles: EventStream::new(33, 0.15),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Bore {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let block_rate = block.sample_rate / block.block_samples as f32;
		let modulation = &mut self.modulation[..block.block_samples];
		self.froth.fill(15.0, 0.45, block_rate, modulation);
		let rush = BedShape {
			high_pass: 300.0,
			band_centre: 650.0 + 500.0 * activity,
			band_q: 0.7,
			low_pass: block.air_cutoff.min(12_000.0),
		};
		let (start, end) = block.gains(0.85);
		self.rush.render(&rush, &start, &end, Some(modulation), left, right);

		let rate = Self::MAX_BUBBLE_RATE * activity;
		self.bubbles.emit(rate, 0.5 * block.level, block, &mut self.grains.pool, |rng| {
			bubble_proposal(rng, (0.0003, 0.003), 2.5, 0.05, 1.0)
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}
