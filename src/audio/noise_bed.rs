//! Spatial noise bed: the continuous, incoherent part of a water sound.
//!
//! Turbulent flow, surf and swash radiate as a superposition of countless independent sources, so
//! their pressure signal is Gaussian noise whose spectrum is set by the process. A bed renders
//! three decorrelated noise chains (coherent, diffuse left, diffuse right; see spatial.rs) through
//! the same spectral shape:
//!   colour (white / pink / brown) -> high pass -> optional resonant band -> low pass
//! The low pass combines the process's own roll-off with air absorption and head shadow.
//! Coefficients are recomputed once per control block; gains are ramped per sample.

use super::dsp::{Noise, NoiseColor, Svf, SvfCoefficients};

/// Spectral shape of a bed for one control block.
#[derive(Clone, Copy)]
pub struct BedShape {
	pub high_pass: f32,
	/// Centre of the resonant band (Hz); 0 disables the band stage.
	pub band_centre: f32,
	pub band_q: f32,
	pub low_pass: f32,
}

#[derive(Clone, Copy)]
struct Chain {
	noise: Noise,
	high: Svf,
	band: Svf,
	low: Svf,
	low_second: Svf,
}

impl Chain {
	#[inline]
	fn next(&mut self, coefficients: &Coefficients) -> f32 {
		let mut value = self.high.high(self.noise.next(), &coefficients.high);
		if let Some(band) = &coefficients.band {
			value = self.band.band(value, band);
		}
		let value = self.low.low(value, &coefficients.low);
		self.low_second.low(value, &coefficients.low)
	}
}

struct Coefficients {
	high: SvfCoefficients,
	band: Option<SvfCoefficients>,
	low: SvfCoefficients,
}

impl Coefficients {
	fn new(shape: &BedShape, sample_rate: f32) -> Self {
		Self {
			high: SvfCoefficients::new(shape.high_pass, 0.707, sample_rate),
			band: (shape.band_centre > 0.0).then(|| SvfCoefficients::new(shape.band_centre, shape.band_q, sample_rate)),
			low: SvfCoefficients::new(shape.low_pass, 0.707, sample_rate),
		}
	}
}

/// Stereo gains of a bed: coherent left / right and diffuse left / right, including the level.
pub type BedGains = [f32; 4];

pub struct NoiseBed {
	chains: [Chain; 3],
	sample_rate: f32,
	/// Scales the shaped noise to unit RMS for the reference shape.
	normalisation: f32,
}

impl NoiseBed {
	pub fn new(seed: u32, color: NoiseColor, reference: &BedShape, sample_rate: f32) -> Self {
		let chain = |offset: u32| Chain {
			noise: Noise::new(seed.wrapping_mul(7919).wrapping_add(offset * 104_729), color),
			high: Svf::default(),
			band: Svf::default(),
			low: Svf::default(),
			low_second: Svf::default(),
		};
		let mut bed = Self { chains: [chain(1), chain(2), chain(3)], sample_rate, normalisation: 1.0 };
		bed.normalisation = bed.measure_normalisation(reference);
		bed
	}

	/// Runs a copy of the first chain for half a second to find the RMS of the reference shape.
	fn measure_normalisation(&self, reference: &BedShape) -> f32 {
		let coefficients = Coefficients::new(reference, self.sample_rate);
		let mut chain = self.chains[0];
		let count = (self.sample_rate * 0.5) as usize;
		let settle = count / 4;
		let mut power = 0.0f64;
		for index in 0..count {
			let value = chain.next(&coefficients);
			if index >= settle {
				power += (value * value) as f64;
			}
		}
		let rms = (power / (count - settle) as f64).sqrt() as f32;
		1.0 / rms.max(1.0e-6)
	}

	/// Adds the bed into the block. `modulation` (optional) multiplies the amplitude per sample.
	pub fn render(
		&mut self,
		shape: &BedShape,
		start: &BedGains,
		end: &BedGains,
		modulation: Option<&[f32]>,
		left: &mut [f32],
		right: &mut [f32],
	) {
		let loudest = start.iter().chain(end.iter()).fold(0.0f32, |peak, gain| peak.max(gain.abs()));
		let coefficients = Coefficients::new(shape, self.sample_rate);
		if loudest < 1.0e-6 {
			// Keep the filters warm cheaply: nothing audible to add.
			return;
		}

		let count = left.len();
		let step = 1.0 / count as f32;
		let [coherent, diffuse_left, diffuse_right] = &mut self.chains;
		for index in 0..count {
			let t = (index as f32 + 1.0) * step;
			let gain = |slot: usize| start[slot] + (end[slot] - start[slot]) * t;
			let amplitude = self.normalisation * modulation.map_or(1.0, |values| values[index]);
			let centre = coherent.next(&coefficients) * amplitude;
			let side_left = diffuse_left.next(&coefficients) * amplitude;
			let side_right = diffuse_right.next(&coefficients) * amplitude;
			left[index] += centre * gain(0) + side_left * gain(2);
			right[index] += centre * gain(1) + side_right * gain(3);
		}
	}
}
