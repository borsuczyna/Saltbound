//! Per-block control of one layer: click-free smoothing of the scene targets, and the small
//! helpers every synthesis model shares (random amplitude modulation, a filtered grain bus).

use super::bubbles::GrainPool;
use super::dsp::{Envelope, OnePole, Rng};
use super::noise_bed::BedGains;
use super::scene::LayerControl;
use super::spatial::{air_absorption_cutoff, SpatialImage};

/// Smoothing times (s). Water events are fast but control data arrives at the frame rate.
const LEVEL_ATTACK: f32 = 0.025;
const LEVEL_RELEASE: f32 = 0.09;
const IMAGE_TIME: f32 = 0.06;
const TONE_TIME: f32 = 0.08;
const PARAMETER_TIME: f32 = 0.15;
/// Head-shadow cut-off (Hz) for sound arriving fully from behind.
const REAR_CUTOFF: f32 = 6500.0;

/// Control values of one layer for the block being rendered.
pub struct LayerBlock<'a> {
	/// Smoothed RMS level at the end of the block.
	pub level: f32,
	/// Level x spatial gains at the start and end of the block (ramped per sample).
	pub gains_start: BedGains,
	pub gains_end: BedGains,
	/// Low-pass cut-off (Hz) for air absorption and head shadow.
	pub air_cutoff: f32,
	pub intensity: f32,
	pub parameters: [f32; 2],
	/// Latest spatial image (for grain directions).
	pub image: &'a SpatialImage,
	pub block_samples: usize,
	pub sample_rate: f32,
}

impl LayerBlock<'_> {
	/// Gains of a component carrying `share` of the layer's amplitude.
	pub fn gains(&self, share: f32) -> (BedGains, BedGains) {
		(self.gains_start.map(|gain| gain * share), self.gains_end.map(|gain| gain * share))
	}

	/// Saturating 0..1 activity of the layer relative to a reference level.
	pub fn activity(&self, reference: f32) -> f32 {
		1.0 - (-self.level / reference.max(1.0e-9)).exp()
	}
}

/// Smoothed control state of one layer, advanced once per block.
#[derive(Default)]
pub struct SmoothedLayer {
	level: Envelope,
	intensity: Envelope,
	image_gains: [OnePole; 4],
	cutoff: OnePole,
	parameters: [OnePole; 2],
	previous_gains: BedGains,
	initialised: bool,
}

impl SmoothedLayer {
	pub fn advance<'a>(
		&mut self,
		target: &'a LayerControl,
		block_samples: usize,
		sample_rate: f32,
	) -> LayerBlock<'a> {
		let rate = sample_rate / block_samples as f32;
		let attack = OnePole::coefficient(LEVEL_ATTACK, rate);
		let release = OnePole::coefficient(LEVEL_RELEASE, rate);
		let image_rate = OnePole::coefficient(IMAGE_TIME, rate);
		let tone_rate = OnePole::coefficient(TONE_TIME, rate);
		let parameter_rate = OnePole::coefficient(PARAMETER_TIME, rate);

		let image = &target.image;
		let image_target = [image.coherent_left, image.coherent_right, image.diffuse_left, image.diffuse_right];
		let air = air_absorption_cutoff(target.distance);
		let head_shadow = 20_000.0 + (REAR_CUTOFF - 20_000.0) * image.rear;
		let cutoff_target = air.min(head_shadow);
		if !self.initialised {
			for (smoothed, &value) in self.image_gains.iter_mut().zip(&image_target) {
				smoothed.value = value;
			}
			self.cutoff.value = cutoff_target;
			self.initialised = true;
		}

		let level = self.level.follow(target.level, attack, release);
		let intensity = self.intensity.follow(target.intensity, attack, release);
		let mut gains_end = [0.0; 4];
		for (slot, gain) in gains_end.iter_mut().enumerate() {
			*gain = level * self.image_gains[slot].step(image_target[slot], image_rate);
		}
		let gains_start = std::mem::replace(&mut self.previous_gains, gains_end);
		let parameters = [
			self.parameters[0].step(target.parameters[0], parameter_rate),
			self.parameters[1].step(target.parameters[1], parameter_rate),
		];

		LayerBlock {
			level,
			gains_start,
			gains_end,
			air_cutoff: self.cutoff.step(cutoff_target, tone_rate),
			intensity,
			parameters,
			image,
			block_samples,
			sample_rate,
		}
	}
}

/// Smooth random amplitude modulation around 1: low-passed noise updated per block and
/// interpolated per sample. Gives turbulent textures their seething, gurgling motion.
pub struct Modulator {
	rng: Rng,
	filter: OnePole,
	second: OnePole,
	current: f32,
}

impl Modulator {
	pub fn new(seed: u32) -> Self {
		Self { rng: Rng::new(seed), filter: OnePole::default(), second: OnePole::default(), current: 1.0 }
	}

	/// Fills `output` with 1 + depth * n(t), n a unit-variance noise band-limited to `bandwidth` Hz.
	pub fn fill(&mut self, bandwidth: f32, depth: f32, block_rate: f32, output: &mut [f32]) {
		let coefficient = OnePole::cutoff_coefficient(bandwidth, block_rate);
		// Two cascaded one-poles of uniform noise; rescale to unit variance.
		let variance = (1.0 / 3.0) * (coefficient / (2.0 - coefficient)).powf(1.5);
		let first = self.filter.step(self.rng.bipolar(), coefficient);
		let filtered = self.second.step(first, coefficient) / variance.sqrt().max(1.0e-6);
		let target = (1.0 + depth * filtered.clamp(-2.5, 2.5)).max(0.0);
		let start = self.current;
		let step = (target - start) / output.len() as f32;
		for (index, value) in output.iter_mut().enumerate() {
			*value = start + step * (index as f32 + 1.0);
		}
		self.current = target;
	}

	/// Current value without advancing (for modulating parameters instead of amplitude).
	pub fn value(&self) -> f32 {
		self.current
	}
}

/// Grain pool whose output is low-passed for air absorption before it joins the layer.
pub struct GrainBus {
	pub pool: GrainPool,
	scratch_left: Vec<f32>,
	scratch_right: Vec<f32>,
	low_left: OnePole,
	low_right: OnePole,
}

impl GrainBus {
	pub fn new(sample_rate: f32, block_samples: usize) -> Self {
		Self {
			pool: GrainPool::new(sample_rate),
			scratch_left: vec![0.0; block_samples],
			scratch_right: vec![0.0; block_samples],
			low_left: OnePole::default(),
			low_right: OnePole::default(),
		}
	}

	pub fn render(&mut self, cutoff: f32, sample_rate: f32, left: &mut [f32], right: &mut [f32]) {
		if self.pool.active() == 0 {
			return;
		}
		let count = left.len();
		let scratch_left = &mut self.scratch_left[..count];
		let scratch_right = &mut self.scratch_right[..count];
		scratch_left.fill(0.0);
		scratch_right.fill(0.0);
		self.pool.render(scratch_left, scratch_right);

		let coefficient = OnePole::cutoff_coefficient(cutoff, sample_rate);
		for index in 0..count {
			left[index] += self.low_left.step(scratch_left[index], coefficient);
			right[index] += self.low_right.step(scratch_right[index], coefficient);
		}
	}
}
