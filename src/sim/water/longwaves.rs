// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/ocean/longwaves.ts
//
//! Swell in two systems from two storms, the one far, the other nearer. They drive the rim of the
//! shallow water simulation and displace the open sea outside of it, so both agree at the seam.
//!
//! - The groundswell, from far away: swell that has travelled far is narrow in period and
//!   direction, its crests run for hundreds of metres. One long-crested component at the peak period
//!   stands for it, with most of the energy (`regular`). It brings a breaker every period and keeps
//!   a steady rhythm.
//! - A younger swell from a nearer storm, weaker and a little shorter: a narrow JONSWAP (gamma 7,
//!   0.85 to 1.25 times its own peak) with its peak at 1.15 times the groundswell's frequency,
//!   spread in direction by cos^2s((theta - its mean) / 2) with Mitsuyasu's s(f). Eleven components
//!   of equal energy: equal-energy quantiles of the spectrum in frequency, stratified quantiles of
//!   the spreading in direction, the two paired by a golden-ratio permutation.
//! - The two cross at `crossing`, one on each side of the direction setting, which stays their mean
//!   weighted by energy. No component comes in further than 45 degrees off the mean (LIMIT).
//!
//! Where the younger swell's crests meet the groundswell's, a crest stands about a third higher,
//! where they miss, a third lower: every crest rises and falls along the beach, arrives earlier
//! where it is high and breaks there first, and the break runs along it from there.
//!
//! In water this shallow a swell is no sine wave: it is cnoidal, with narrow peaked crests and long
//! flat troughs. The components are summed into one wave with a local amplitude and phase, and that
//! wave gets the cnoidal profile its Ursell number asks for (`seaAt` in
//! `shaders/common/sea_sample.glsl`; `swell_shape` here is its profile on the CPU).
//!
//! Saltbound's island has open sea all round: swash measures directions from the normal of its one
//! beach, here they are measured from the mean heading the panel sets.

use std::f64::consts::PI;

use crate::sim::params::{SwellStage, SWELL_COUNT};

const GRAVITY: f64 = 9.81;
/// Frequencies of the younger swell, in units of its own peak frequency: the narrow core of its spectrum.
const SWELL_BAND: (f64, f64) = (0.85, 1.25);
/// No component comes in further than this off the mean heading, radians.
const LIMIT: f64 = PI / 4.0;
/// Harmonics of the cnoidal profile. Six carry the crest up to q = 0.45 within a few per cent.
#[cfg(test)]
const SWELL_HARMONICS: usize = 6;
/// Highest nome q of the profile (SWELL_PEAK in sea_sample.glsl).
#[cfg(test)]
const SWELL_PEAK: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swell {
	/// Significant height on the shelf, m: four times the standard deviation.
	pub height: f64,
	/// Peak period of the groundswell in seconds.
	pub period: f64,
	/// Mean travel direction in radians, 0 = towards +X, PI / 2 = towards +Z.
	pub direction: f64,
	/// Directional spreading of the younger swell: s_max at its peak (10 wind sea, 25 young swell).
	pub spreading: f64,
	/// Peak enhancement gamma of the younger swell's JONSWAP spectrum.
	pub peakedness: f64,
	/// Share of the energy in the groundswell, 0..1.
	pub regular: f64,
	/// Angle between the mean directions of the two systems, radians.
	pub crossing: f64,
	/// Peak frequency of the younger swell in units of the groundswell's.
	pub young_peak: f64,
}

impl Default for Swell {
	fn default() -> Self {
		Self {
			height: 0.42,
			period: 7.7,
			direction: PI / 2.0 - 0.16,
			spreading: 25.0,
			peakedness: 7.0,
			regular: 0.9,
			crossing: PI / 4.0,
			young_peak: 1.15,
		}
	}
}

/// Linear dispersion, solved with Newton's method from Eckart's estimate.
pub fn wavenumber(omega: f64, depth: f64) -> f64 {
	let deep = omega * omega / GRAVITY;
	let mut k = deep / (deep * depth).max(1e-6).tanh().sqrt();
	for _ in 0..6 {
		let t = (k * depth).tanh();
		let f = GRAVITY * k * t - omega * omega;
		let df = GRAVITY * (t + k * depth * (1.0 - t * t));
		k -= f / df;
	}
	k
}

/// Weights of the cnoidal harmonics for a wave of crest-to-trough height `height`, wavenumber `k`
/// and depth `depth`, scaled so that crest minus trough stays `height`.
#[cfg(test)]
pub fn swell_shape(height: f64, k: f64, depth: f64) -> Vec<f64> {
	let length = 2.0 * PI / k;
	let ursell = height * length * length / (depth * depth * depth);
	let t = ((ursell - 10.0) / 30.0).clamp(0.0, 1.0);
	let blend = t * t * (3.0 - 2.0 * t);
	let q = (ursell / 210.0 * (1.0 - blend) + (-2.0 * PI * PI / (3.0 * ursell.max(1e-6)).sqrt()).exp() * blend).min(SWELL_PEAK);
	let r: Vec<f64> = (1..=SWELL_HARMONICS)
		.map(|n| n as f64 * q.powi(n as i32 - 1) * (1.0 - q * q) / (1.0 - q.powi(2 * n as i32)))
		.collect();
	let odd: f64 = r.iter().step_by(2).sum();
	r.iter().map(|v| v / odd).collect()
}

/// JONSWAP spectrum up to a constant, at frequency f in units of the peak frequency.
fn jonswap(f: f64, gamma: f64) -> f64 {
	if f <= 0.0 {
		return 0.0;
	}
	let sigma = if f <= 1.0 { 0.07 } else { 0.09 };
	f.powi(-5) * (-1.25 * f.powi(-4)).exp() * gamma.powf((-(f - 1.0).powi(2) / (2.0 * sigma * sigma)).exp())
}

/// Mitsuyasu's spreading exponent at frequency f (units of the peak frequency).
fn spreading_at(f: f64, s_max: f64) -> f64 {
	s_max * if f <= 1.0 { f.powi(5) } else { f.powf(-2.5) }
}

/// The angle below which a share u of cos^2s(theta / 2) lies, theta from -PI to PI.
fn spread_quantile(s: f64, u: f64) -> f64 {
	const N: usize = 720;
	let density = |i: usize| ((-PI + 2.0 * PI * i as f64 / N as f64) / 2.0).cos().powf(2.0 * s);
	let mut cdf = vec![0.0; N + 1];
	for i in 1..=N {
		cdf[i] = cdf[i - 1] + 0.5 * (density(i - 1) + density(i));
	}
	let target = u * cdf[N];
	let mut i = 1;
	while i < N && cdf[i] < target {
		i += 1;
	}
	let t = (target - cdf[i - 1]) / (cdf[i] - cdf[i - 1]).max(1e-300);
	-PI + 2.0 * PI / N as f64 * (i as f64 - 1.0 + t)
}

/// Frequencies that split the JONSWAP within the band into `count` parts of equal energy.
fn equal_energy_frequencies(gamma: f64, count: usize) -> Vec<f64> {
	const N: usize = 400;
	let (lo, hi) = SWELL_BAND;
	let step = (hi - lo) / N as f64;
	let mut cdf = vec![0.0; N + 1];
	for i in 1..=N {
		let a = jonswap(lo + (i - 1) as f64 * step, gamma);
		let b = jonswap(lo + i as f64 * step, gamma);
		cdf[i] = cdf[i - 1] + 0.5 * (a + b) * step;
	}
	let mut out = Vec::with_capacity(count);
	let mut i = 1;
	for j in 0..count {
		let target = (j as f64 + 0.5) / count as f64 * cdf[N];
		while i < N && cdf[i] < target {
			i += 1;
		}
		out.push(lo + step * (i as f64 - 1.0 + (target - cdf[i - 1]) / (cdf[i] - cdf[i - 1]).max(1e-300)));
	}
	out
}

/// One swell component: wavenumber vector, angular frequency, phase at time 0, amplitude,
/// velocity factor c / h and direction.
#[derive(Clone, Copy, Debug)]
struct Component {
	k: [f64; 2],
	omega: f64,
	phase: f64,
	amplitude: f64,
	speed_factor: f64,
	direction: [f64; 2],
}

pub struct LongWaves {
	swell: Swell,
	shelf_depth: f64,
	components: Vec<Component>,
}

impl LongWaves {
	pub fn new(swell: Swell, shelf_depth: f64) -> Self {
		let mut waves = Self { swell, shelf_depth, components: Vec::new() };
		waves.build();
		waves
	}

	pub fn swell(&self) -> Swell {
		self.swell
	}

	/// Rebuilds the components when the settings changed.
	pub fn set(&mut self, swell: Swell) {
		if swell != self.swell {
			self.swell = swell;
			self.build();
		}
	}

	fn build(&mut self) {
		let Swell { height, period, direction, spreading, peakedness, regular, crossing, young_peak } = self.swell;
		let young = SWELL_COUNT - 1;
		// Directions: the groundswell turned away from the mean by (1 - regular) of the crossing,
		// the younger swell the other way by regular of it, so that the setting stays their mean
		// weighted by energy. swash turns them away from the beach normal; on an island the mean
		// heading takes its place, and the groundswell takes the clockwise side.
		let core = direction + (1.0 - regular) * crossing;
		let mean = direction - regular * crossing;

		// The younger swell: frequencies in units of its own peak and the direction quantile of
		// each, paired by a golden-ratio permutation, so the directions stay balanced around its
		// mean and no frequency is tied to a side. Its spread is narrowed where a component would
		// come in further than LIMIT off the mean heading.
		let step = (young as f64 * 0.61803398875).round() as usize;
		let own = equal_energy_frequencies(peakedness, young);
		let off: Vec<f64> = own
			.iter()
			.enumerate()
			.map(|(j, &f)| spread_quantile(spreading_at(f, spreading), (((j * step) % young) as f64 + 0.5) / young as f64))
			.collect();
		let m = mean - direction;
		let widest_left = off.iter().cloned().fold(1e-9, f64::max);
		let widest_right = off.iter().map(|v| -v).fold(1e-9, f64::max);
		let narrow = ((LIMIT - m) / widest_left).min((LIMIT + m) / widest_right).clamp(0.0, 1.0);

		// Frequencies in units of the groundswell's peak, and directions: the groundswell first.
		let mut waves = vec![(1.0, core)];
		waves.extend(own.iter().zip(&off).map(|(&f, &o)| (f * young_peak, mean + narrow * o)));
		self.components = waves
			.iter()
			.enumerate()
			.map(|(i, &(f, dir))| {
				let omega = 2.0 * PI * f / period;
				let k = wavenumber(omega, self.shelf_depth);
				let (dz, dx) = dir.sin_cos();
				// Each carries its share of the variance (height / 4)^2: the groundswell `regular`,
				// the others the rest in equal parts.
				let share = if i == 0 { regular } else { (1.0 - regular) / young as f64 };
				Component {
					k: [k * dx, k * dz],
					omega,
					phase: 2.0 * PI * ((i as f64 * 0.5698402909 + 0.17) % 1.0),
					amplitude: height / 4.0 * (2.0 * share).sqrt(),
					speed_factor: omega / (k * self.shelf_depth),
					direction: [dx, dz],
				}
			})
			.collect();
	}

	/// The swell at `time` with every amplitude times `gain`. The phases are formed here in double
	/// precision: omega times an f32 time on the GPU loses centimetres of crest position within hours.
	pub fn stage(&self, time: f64, gain: f64, far_depth: f32) -> SwellStage {
		let mut stage = SwellStage {
			wave: [[0.0; 4]; SWELL_COUNT],
			amp: [[0.0; 4]; SWELL_COUNT],
			heading: [0.0; 4],
			big: [0.0; 4],
		};
		for (i, c) in self.components.iter().enumerate() {
			let phase = c.phase - c.omega * time;
			let wrapped = phase - 2.0 * PI * (phase / (2.0 * PI) + 0.5).floor();
			stage.wave[i] = [c.k[0] as f32, c.k[1] as f32, c.omega as f32, wrapped as f32];
			stage.amp[i] =
				[(c.amplitude * gain) as f32, c.speed_factor as f32, c.direction[0] as f32, c.direction[1] as f32];
		}
		let (sin, cos) = self.swell.direction.sin_cos();
		stage.heading = [cos as f32, sin as f32, self.shelf_depth as f32, far_depth];
		stage
	}

	/// Elevation inside the square on the CPU: the components summed into one wave with the
	/// cnoidal profile, as `seaAt` does on the GPU.
	#[cfg(test)]
	pub fn elevation(&self, x: f64, z: f64, time: f64) -> f64 {
		let (mut big_x, mut big_y) = (0.0, 0.0);
		for c in &self.components {
			let p = c.k[0] * x + c.k[1] * z - c.omega * time + c.phase;
			big_x += c.amplitude * p.cos();
			big_y += c.amplitude * p.sin();
		}
		let a = big_x.hypot(big_y);
		if a < 1e-9 {
			return 0.0;
		}
		let k0 = self.components[0].k[0].hypot(self.components[0].k[1]);
		let weights = swell_shape(2.0 * a, k0, self.shelf_depth);
		let phi = big_y.atan2(big_x);
		a * weights.iter().enumerate().map(|(n, w)| w * ((n + 1) as f64 * phi).cos()).sum::<f64>()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn dispersion_holds() {
		for &(omega, depth) in &[(0.8, 3.8), (2.0, 1.0), (0.5, 15.0)] {
			let k = wavenumber(omega, depth);
			let residual = GRAVITY * k * (k * depth).tanh() - omega * omega;
			assert!(residual.abs() < 1e-9, "residual {residual}");
		}
	}

	#[test]
	fn cnoidal_shape_keeps_height() {
		// Crest minus trough of the profile is the height it was built for.
		let k = wavenumber(2.0 * PI / 7.7, 3.8);
		let w = swell_shape(0.6, k, 3.8);
		let profile = |phi: f64| w.iter().enumerate().map(|(n, v)| v * ((n + 1) as f64 * phi).cos()).sum::<f64>();
		let crest = profile(0.0);
		let trough = profile(PI);
		assert!(((crest - trough) - 2.0).abs() < 1e-9, "crest {crest} trough {trough}");
		// Peaked: the crest stands higher above the mean than the trough lies below it.
		assert!(crest > -trough);
	}

	#[test]
	fn significant_height_matches() {
		// Four standard deviations of the elevation over a long record at one place.
		let waves = LongWaves::new(Swell::default(), 3.8);
		let samples = 20000;
		let mut sum = 0.0;
		let mut sum2 = 0.0;
		for i in 0..samples {
			let e = waves.elevation(3.0, -7.0, i as f64 * 0.37);
			sum += e;
			sum2 += e * e;
		}
		let mean = sum / samples as f64;
		let hs = 4.0 * (sum2 / samples as f64 - mean * mean).sqrt();
		assert!((hs - 0.42).abs() < 0.06, "Hs {hs}");
	}

	#[test]
	fn directions_stay_within_limit() {
		let waves = LongWaves::new(Swell { direction: 1.0, ..Swell::default() }, 3.8);
		for c in &waves.components {
			let angle = c.direction[1].atan2(c.direction[0]);
			assert!((angle - 1.0).abs() <= LIMIT + 1e-6, "angle {angle}");
		}
	}
}
