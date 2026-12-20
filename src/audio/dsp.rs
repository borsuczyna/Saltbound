//! Allocation-free DSP primitives shared by every synthesis model: random numbers, coloured
//! noise, a topology-preserving state-variable filter, one-pole smoothers and a fast sine.

use std::f32::consts::{PI, TAU};

/// xorshift32 generator: deterministic, tiny state, good enough for audio noise.
#[derive(Clone, Copy)]
pub struct Rng {
	state: u32,
}

impl Rng {
	pub fn new(seed: u32) -> Self {
		Self { state: seed.wrapping_mul(0x9e37_79b9).max(1) }
	}

	pub fn next_u32(&mut self) -> u32 {
		let mut x = self.state;
		x ^= x << 13;
		x ^= x >> 17;
		x ^= x << 5;
		self.state = x;
		x
	}

	/// Uniform in [0, 1).
	pub fn unit(&mut self) -> f32 {
		(self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
	}

	/// Uniform in [-1, 1).
	pub fn bipolar(&mut self) -> f32 {
		self.unit() * 2.0 - 1.0
	}

	pub fn range(&mut self, low: f32, high: f32) -> f32 {
		low + (high - low) * self.unit()
	}

	/// Log-uniform in [low, high].
	pub fn log_range(&mut self, low: f32, high: f32) -> f32 {
		low * (high / low).powf(self.unit())
	}

	/// Sample of a power law p(x) ~ x^-exponent on [low, high] (inverse CDF).
	pub fn power_law(&mut self, low: f32, high: f32, exponent: f32) -> f32 {
		let u = self.unit();
		if (exponent - 1.0).abs() < 1.0e-3 {
			return low * (high / low).powf(u);
		}
		let k = 1.0 - exponent;
		let low_k = low.powf(k);
		let high_k = high.powf(k);
		(low_k + u * (high_k - low_k)).powf(1.0 / k)
	}

	/// Number of events of a Poisson process with the given mean (Knuth for small means).
	pub fn poisson(&mut self, mean: f32) -> u32 {
		if mean <= 0.0 {
			return 0;
		}
		if mean > 30.0 {
			let gaussian = (self.unit() + self.unit() + self.unit() + self.unit() - 2.0) * 1.732;
			return (mean + gaussian * mean.sqrt()).max(0.0).round() as u32;
		}
		let limit = (-mean).exp();
		let mut product = self.unit();
		let mut count = 0;
		while product > limit {
			count += 1;
			product *= self.unit();
		}
		count
	}
}

/// Spectral colour of a noise source.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NoiseColor {
	White,
	/// -3 dB / octave (Paul Kellet's economy filter).
	Pink,
	/// -6 dB / octave (leaky integrator).
	Brown,
}

/// Coloured noise generator with its own random stream.
#[derive(Clone, Copy)]
pub struct Noise {
	rng: Rng,
	color: NoiseColor,
	pink: [f32; 3],
	brown: f32,
}

impl Noise {
	pub fn new(seed: u32, color: NoiseColor) -> Self {
		Self { rng: Rng::new(seed), color, pink: [0.0; 3], brown: 0.0 }
	}

	#[inline]
	pub fn next(&mut self) -> f32 {
		let white = self.rng.bipolar();
		match self.color {
			NoiseColor::White => white,
			NoiseColor::Pink => {
				let pink = &mut self.pink;
				pink[0] = 0.99765 * pink[0] + white * 0.099_046;
				pink[1] = 0.96300 * pink[1] + white * 0.296_516_4;
				pink[2] = 0.57000 * pink[2] + white * 1.052_691_3;
				(pink[0] + pink[1] + pink[2] + white * 0.1848) * 0.28
			}
			NoiseColor::Brown => {
				self.brown = 0.996 * self.brown + white * 0.06;
				self.brown * 1.6
			}
		}
	}
}

/// Coefficients of a state-variable filter (Zavalishin's topology-preserving transform).
#[derive(Clone, Copy, Default)]
pub struct SvfCoefficients {
	g: f32,
	k: f32,
	a1: f32,
	a2: f32,
	a3: f32,
}

impl SvfCoefficients {
	/// `cutoff` in Hz, `q` resonance (0.707 = Butterworth for the low / high pass outputs).
	pub fn new(cutoff: f32, q: f32, sample_rate: f32) -> Self {
		let cutoff = cutoff.clamp(10.0, 0.47 * sample_rate);
		let g = (PI * cutoff / sample_rate).tan();
		let k = 1.0 / q.max(0.05);
		let a1 = 1.0 / (1.0 + g * (g + k));
		Self { g, k, a1, a2: g * a1, a3: g * g * a1 }
	}
}

/// Outputs of one state-variable filter step.
pub struct SvfOutput {
	pub low: f32,
	pub band: f32,
	pub high: f32,
}

/// State of a state-variable filter. Stable under per-block coefficient modulation.
#[derive(Clone, Copy, Default)]
pub struct Svf {
	ic1: f32,
	ic2: f32,
}

impl Svf {
	#[inline]
	pub fn process(&mut self, input: f32, c: &SvfCoefficients) -> SvfOutput {
		let v3 = input - self.ic2;
		let v1 = c.a1 * self.ic1 + c.a2 * v3;
		let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
		self.ic1 = 2.0 * v1 - self.ic1;
		self.ic2 = 2.0 * v2 - self.ic2;
		SvfOutput { low: v2, band: v1, high: input - c.k * v1 - v2 }
	}

	#[inline]
	pub fn low(&mut self, input: f32, c: &SvfCoefficients) -> f32 {
		self.process(input, c).low
	}

	#[inline]
	pub fn high(&mut self, input: f32, c: &SvfCoefficients) -> f32 {
		self.process(input, c).high
	}

	/// Band pass normalised to unity gain at the centre frequency.
	#[inline]
	pub fn band(&mut self, input: f32, c: &SvfCoefficients) -> f32 {
		self.process(input, c).band * c.k
	}
}

/// One-pole low pass used for smoothing control values and gentle tone shaping.
#[derive(Clone, Copy, Default)]
pub struct OnePole {
	pub value: f32,
}

impl OnePole {
	/// Coefficient for a time constant `seconds` at `rate` updates per second.
	pub fn coefficient(seconds: f32, rate: f32) -> f32 {
		1.0 - (-1.0 / (seconds.max(1.0e-5) * rate)).exp()
	}

	/// Coefficient of a low pass with the given cutoff (Hz).
	pub fn cutoff_coefficient(cutoff: f32, sample_rate: f32) -> f32 {
		1.0 - (-TAU * cutoff.min(0.45 * sample_rate) / sample_rate).exp()
	}

	#[inline]
	pub fn step(&mut self, target: f32, coefficient: f32) -> f32 {
		self.value += (target - self.value) * coefficient;
		self.value
	}
}

/// Smoother with separate attack and release time constants (per control block).
#[derive(Clone, Copy, Default)]
pub struct Envelope {
	pub value: f32,
}

impl Envelope {
	pub fn follow(&mut self, target: f32, attack: f32, release: f32) -> f32 {
		let coefficient = if target > self.value { attack } else { release };
		self.value += (target - self.value) * coefficient;
		self.value
	}
}

/// Sine of `phase` turns (any real value), 4th order polynomial, error below 0.1 %.
#[inline]
pub fn fast_sine(phase: f32) -> f32 {
	let x = phase - phase.floor();
	// Map to [-0.5, 0.5) turns then use a symmetric parabola with a precision correction.
	let t = if x < 0.5 { x } else { x - 1.0 };
	let parabola = 8.0 * t - 16.0 * t * t.abs();
	0.225 * (parabola * parabola.abs() - parabola) + parabola
}

/// Equal-power stereo gains for a pan position in [-1 (left), 1 (right)].
#[inline]
pub fn equal_power_pan(pan: f32) -> (f32, f32) {
	let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
	(angle.cos(), angle.sin())
}

/// Linear amplitude of a level in decibels.
pub fn decibels(level: f32) -> f32 {
	10.0f32.powf(level / 20.0)
}
