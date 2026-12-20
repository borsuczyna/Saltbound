//! Small and local flows: trickling channels, pouring into pits, turbulent eddies, impacts against
//! rocks and walls, and gentle lapping at the waterline.
//!
//! Trickle (channel flow, the dug-trench case). A shallow stream is acoustically a bubbly flow: the
//! "babbling brook" sound is almost entirely made of air bubbles trapped where the surface folds
//! over roughness, each ringing at its Minnaert frequency with a rising chirp as it rises
//! (van den Doel 2005). Radii follow p(a) ~ a^-2.4 between 1 mm and a maximum set by the flow depth
//! (a_max = depth / 3, 2-9 mm), the chirp ratio is 0.1, and the event rate grows with the channel
//! energy (depth x speed^2) and the flow speed. Under it sits a quiet "babble" band of pink noise
//! whose centre rises with speed (0.5-1.4 kHz) and gurgles with a 7 Hz random modulation. When the
//! flow stops, the channel energy and therefore the whole layer fade out.
//!
//! Pour (water falling into a pit). A plunging jet entrains bubbles at its foot; larger drops mean
//! faster impact and larger bubbles. Bubbles of 1 mm up to 3-7 mm (by drop height) at a high rate,
//! a splashy noise band 1.8-2.6 kHz with a 20 Hz modulation and a low "thrum" from big flows.
//!
//! Turbulence. Eddies and wakes in wetted flow gurgle: pink noise through a resonant band whose
//! centre wanders between 300 and 800 Hz, strongly modulated at 4 Hz, with occasional large
//! bubbles (2-6 mm).
//!
//! Impact. Water slapping a rock or a sand wall: resonant noise bursts (0.6-2.5 kHz, 3 ms attack,
//! 35-80 ms decay) followed by a few bubbles. Sudden rises of the impact intensity (a wave front
//! arriving) trigger extra, stronger slaps.
//!
//! Lapping. Calm water rising and falling at the waterline: soft low slaps (0.3-1.2 kHz bursts with
//! a slower attack), an occasional "plop" of a 3-9 mm bubble, and a brown-noise slosh below 700 Hz
//! breathing at about 0.8 Hz.

use super::control::{GrainBus, LayerBlock, Modulator};
use super::dsp::{Envelope, NoiseColor, OnePole, Rng};
use super::events::{EventStream, GrainProposal};
use super::bubbles::{grain_energy, GrainKind};
use super::noise_bed::{BedShape, NoiseBed};
use super::surf::bubble_proposal;
use super::LayerSynth;

/// Resonant noise burst ("slap").
fn burst(rng: &mut Rng, centre: (f32, f32), attack: (f32, f32), decay: (f32, f32), strength: (f32, f32)) -> GrainProposal {
	let decay_rate = rng.log_range(decay.0, decay.1);
	GrainProposal {
		kind: GrainKind::Burst {
			centre: rng.log_range(centre.0, centre.1),
			q: 0.8,
			attack: rng.range(attack.0, attack.1),
			decay_rate,
			seed: rng.next_u32(),
		},
		relative_amplitude: rng.log_range(strength.0, strength.1),
		energy: grain_energy(decay_rate, false),
	}
}

pub struct Trickle {
	babble: NoiseBed,
	gurgle: Modulator,
	modulation: Vec<f32>,
	bubbles: EventStream,
	grains: GrainBus,
}

impl Trickle {
	const FULL_LEVEL: f32 = 0.03;
	const MAX_BUBBLE_RATE: f32 = 320.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let babble = BedShape { high_pass: 150.0, band_centre: 800.0, band_q: 1.2, low_pass: 5000.0 };
		Self {
			babble: NoiseBed::new(81, NoiseColor::Pink, &babble, sample_rate),
			gurgle: Modulator::new(82),
			modulation: vec![1.0; block_samples],
			bubbles: EventStream::new(83, 0.06),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Trickle {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let [speed, depth] = block.parameters;
		let speed_factor = (0.5 + speed).clamp(0.5, 1.6);

		let block_rate = block.sample_rate / block.block_samples as f32;
		let modulation = &mut self.modulation[..block.block_samples];
		self.gurgle.fill(7.0, 0.5, block_rate, modulation);
		let babble = BedShape {
			high_pass: 150.0,
			band_centre: 500.0 + 600.0 * speed.clamp(0.0, 1.5),
			band_q: 1.2,
			low_pass: block.air_cutoff.min(5000.0),
		};
		let (start, end) = block.gains(0.5);
		self.babble.render(&babble, &start, &end, Some(modulation), left, right);

		let largest = (depth / 3.0).clamp(0.002, 0.009);
		let rate = Self::MAX_BUBBLE_RATE * activity * speed_factor;
		self.bubbles.emit(rate, 0.85 * block.level, block, &mut self.grains.pool, |rng| {
			bubble_proposal(rng, (0.001, largest), 2.4, 0.1, 1.2)
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}

pub struct Pour {
	splash: NoiseBed,
	thrum: NoiseBed,
	churn: Modulator,
	modulation: Vec<f32>,
	bubbles: EventStream,
	grains: GrainBus,
}

impl Pour {
	const FULL_LEVEL: f32 = 0.04;
	const MAX_BUBBLE_RATE: f32 = 700.0;
	const THRUM: BedShape = BedShape { high_pass: 60.0, band_centre: 0.0, band_q: 0.7, low_pass: 250.0 };

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let splash = BedShape { high_pass: 400.0, band_centre: 2000.0, band_q: 0.6, low_pass: 11_000.0 };
		Self {
			splash: NoiseBed::new(91, NoiseColor::Pink, &splash, sample_rate),
			thrum: NoiseBed::new(92, NoiseColor::Brown, &Self::THRUM, sample_rate),
			churn: Modulator::new(93),
			modulation: vec![1.0; block_samples],
			bubbles: EventStream::new(94, 0.05),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Pour {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let drop = block.parameters[0].clamp(0.0, 1.5);

		let block_rate = block.sample_rate / block.block_samples as f32;
		let modulation = &mut self.modulation[..block.block_samples];
		self.churn.fill(20.0, 0.5, block_rate, modulation);
		let splash = BedShape {
			high_pass: 400.0,
			band_centre: 1800.0 + 800.0 * drop.min(1.0),
			band_q: 0.6,
			low_pass: block.air_cutoff.min(11_000.0),
		};
		let (start, end) = block.gains(0.55);
		self.splash.render(&splash, &start, &end, Some(modulation), left, right);
		let (start, end) = block.gains(0.3 * drop.min(1.0) * activity);
		self.thrum.render(&Self::THRUM, &start, &end, None, left, right);

		let largest = 0.003 + 0.004 * drop.min(1.0);
		self.bubbles.emit(Self::MAX_BUBBLE_RATE * activity, 0.75 * block.level, block, &mut self.grains.pool, |rng| {
			bubble_proposal(rng, (0.001, largest), 2.0, 0.05, 1.1)
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}

pub struct Turbulence {
	gurgle: NoiseBed,
	pulse: Modulator,
	wander: Modulator,
	modulation: Vec<f32>,
	scratch: Vec<f32>,
	bubbles: EventStream,
	grains: GrainBus,
}

impl Turbulence {
	const FULL_LEVEL: f32 = 0.03;
	const MAX_BUBBLE_RATE: f32 = 60.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let gurgle = BedShape { high_pass: 120.0, band_centre: 500.0, band_q: 1.4, low_pass: 4000.0 };
		Self {
			gurgle: NoiseBed::new(101, NoiseColor::Pink, &gurgle, sample_rate),
			pulse: Modulator::new(102),
			wander: Modulator::new(103),
			modulation: vec![1.0; block_samples],
			scratch: vec![1.0; block_samples],
			bubbles: EventStream::new(104, 0.1),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Turbulence {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let block_rate = block.sample_rate / block.block_samples as f32;
		let samples = block.block_samples;
		self.pulse.fill(4.0, 0.6, block_rate, &mut self.modulation[..samples]);
		self.wander.fill(1.5, 0.5, block_rate, &mut self.scratch[..samples]);
		let gurgle = BedShape {
			high_pass: 120.0,
			band_centre: (520.0 * self.wander.value()).clamp(300.0, 800.0),
			band_q: 1.4,
			low_pass: block.air_cutoff.min(4000.0),
		};
		let (start, end) = block.gains(0.75);
		self.gurgle.render(&gurgle, &start, &end, Some(&self.modulation[..samples]), left, right);

		self.bubbles.emit(Self::MAX_BUBBLE_RATE * activity, 0.6 * block.level, block, &mut self.grains.pool, |rng| {
			bubble_proposal(rng, (0.002, 0.006), 2.0, 0.08, 1.0)
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}

pub struct Impact {
	slaps: EventStream,
	bubbles: EventStream,
	fast: Envelope,
	slow: OnePole,
	grains: GrainBus,
}

impl Impact {
	const FULL_LEVEL: f32 = 0.04;
	const MAX_SLAP_RATE: f32 = 18.0;
	const ONSET_SLAP_RATE: f32 = 60.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		Self {
			slaps: EventStream::new(111, 0.1),
			bubbles: EventStream::new(112, 0.1),
			fast: Envelope::default(),
			slow: OnePole::default(),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Impact {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let block_rate = block.sample_rate / block.block_samples as f32;
		let fast = self.fast.follow(block.level, OnePole::coefficient(0.02, block_rate), OnePole::coefficient(0.1, block_rate));
		let slow = self.slow.step(block.level, OnePole::coefficient(0.4, block_rate));
		let onset = ((fast - 1.4 * slow) / Self::FULL_LEVEL).clamp(0.0, 1.0);

		let activity = block.activity(Self::FULL_LEVEL);
		let rate = Self::MAX_SLAP_RATE * activity + Self::ONSET_SLAP_RATE * onset;
		self.slaps.emit(rate, 0.85 * block.level.max(fast), block, &mut self.grains.pool, |rng| {
			burst(rng, (600.0, 2500.0), (0.002, 0.004), (12.0, 28.0), (0.4, 1.0))
		});
		self.bubbles.emit(3.0 * rate, 0.45 * block.level, block, &mut self.grains.pool, |rng| {
			bubble_proposal(rng, (0.001, 0.005), 2.0, 0.06, 1.0)
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}

pub struct Lapping {
	slosh: NoiseBed,
	breathing: Modulator,
	modulation: Vec<f32>,
	slaps: EventStream,
	plops: EventStream,
	grains: GrainBus,
}

impl Lapping {
	const FULL_LEVEL: f32 = 0.03;
	const MAX_SLAP_RATE: f32 = 7.0;

	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		let slosh = BedShape { high_pass: 50.0, band_centre: 0.0, band_q: 0.7, low_pass: 700.0 };
		Self {
			slosh: NoiseBed::new(121, NoiseColor::Brown, &slosh, sample_rate),
			breathing: Modulator::new(122),
			modulation: vec![1.0; block_samples],
			slaps: EventStream::new(123, 0.15),
			plops: EventStream::new(124, 0.15),
			grains: GrainBus::new(sample_rate, block_samples),
		}
	}
}

impl LayerSynth for Lapping {
	fn render(&mut self, block: &LayerBlock, left: &mut [f32], right: &mut [f32]) {
		let activity = block.activity(Self::FULL_LEVEL);
		let block_rate = block.sample_rate / block.block_samples as f32;
		let modulation = &mut self.modulation[..block.block_samples];
		self.breathing.fill(0.8, 0.6, block_rate, modulation);
		let slosh = BedShape { high_pass: 50.0, band_centre: 0.0, band_q: 0.7, low_pass: block.air_cutoff.min(700.0) };
		let (start, end) = block.gains(0.3);
		self.slosh.render(&slosh, &start, &end, Some(modulation), left, right);

		let rate = Self::MAX_SLAP_RATE * activity;
		self.slaps.emit(rate, 0.7 * block.level, block, &mut self.grains.pool, |rng| {
			burst(rng, (300.0, 1200.0), (0.004, 0.010), (15.0, 35.0), (0.3, 1.0))
		});
		self.plops.emit(0.6 * rate, 0.4 * block.level, block, &mut self.grains.pool, |rng| {
			bubble_proposal(rng, (0.003, 0.009), 1.5, 0.12, 1.0)
		});
		self.grains.render(block.air_cutoff, block.sample_rate, left, right);
	}
}
