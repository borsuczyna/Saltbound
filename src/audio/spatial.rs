//! Spatialisation: turns per-sector energies into stereo images, and distance into air absorption.
//!
//! A layer of water sound is usually an extended, incoherent source (a whole shoreline, a sheet
//! of swash) and sometimes a compact one (a trickling trench). Each layer is rendered as
//!   - a COHERENT part, one noise signal panned with equal power to the energy-weighted mean
//!     direction; its share is the length of the mean resultant vector (1 = all energy from one
//!     direction, 0 = evenly spread around the listener);
//!   - a DIFFUSE part, two decorrelated noise signals whose left / right powers are the sums of the
//!     sector energies times the equal-power pan law of every sector.
//! Sources behind the listener get a rear fraction used for a gentle head-shadow low pass, the
//! only front / back cue stereo can carry. Discrete grains (bubbles, pops, slaps) pick a sector
//! with probability proportional to its energy and are panned individually.

use glam::Vec2;

use super::descriptors::{sector_direction, SECTORS};
use super::dsp::equal_power_pan;

/// Listener orientation on the horizontal plane.
#[derive(Clone, Copy)]
pub struct ListenerFrame {
	pub right: Vec2,
	pub forward: Vec2,
}

impl ListenerFrame {
	/// From the camera's horizontal forward vector (x, z).
	pub fn from_forward(forward: Vec2) -> Self {
		let forward = forward.try_normalize().unwrap_or(Vec2::new(0.0, -1.0));
		// Camera right = forward rotated clockwise when seen from above (x right, z towards viewer).
		Self { forward, right: Vec2::new(-forward.y, forward.x) }
	}

	/// (pan in [-1, 1], frontness in [-1, 1]) of a world sector.
	pub fn relative(&self, sector: usize) -> (f32, f32) {
		let direction = sector_direction(sector);
		(direction.dot(self.right), direction.dot(self.forward))
	}
}

/// Stereo rendering gains of an extended source (sum of squares = 1) plus per-sector data for grains.
#[derive(Clone, Copy)]
pub struct SpatialImage {
	pub coherent_left: f32,
	pub coherent_right: f32,
	pub diffuse_left: f32,
	pub diffuse_right: f32,
	/// Fraction of the energy arriving from behind the listener.
	pub rear: f32,
	/// Normalised sector energies (sum 1) for choosing grain directions.
	pub sector_weights: [f32; SECTORS],
	/// Pan position of every sector relative to the listener.
	pub sector_pan: [f32; SECTORS],
}

impl Default for SpatialImage {
	fn default() -> Self {
		let centre = std::f32::consts::FRAC_1_SQRT_2;
		Self {
			coherent_left: centre,
			coherent_right: centre,
			diffuse_left: 0.0,
			diffuse_right: 0.0,
			rear: 0.0,
			sector_weights: [1.0 / SECTORS as f32; SECTORS],
			sector_pan: [0.0; SECTORS],
		}
	}
}

impl SpatialImage {
	pub fn from_sectors(energies: &[f32; SECTORS], listener: &ListenerFrame) -> Self {
		let total: f32 = energies.iter().sum();
		let mut image = Self::default();
		for sector in 0..SECTORS {
			image.sector_pan[sector] = listener.relative(sector).0;
		}
		if total <= 1.0e-12 {
			return image;
		}

		let mut resultant = Vec2::ZERO;
		let mut left_power = 0.0;
		let mut right_power = 0.0;
		let mut rear = 0.0;
		for (sector, &energy) in energies.iter().enumerate() {
			let weight = energy / total;
			let (pan, front) = listener.relative(sector);
			let (left, right) = equal_power_pan(pan);
			resultant += Vec2::new(pan, front) * weight;
			left_power += weight * left * left;
			right_power += weight * right * right;
			rear += weight * (-front).max(0.0);
			image.sector_weights[sector] = weight;
		}

		let coherence = resultant.length().clamp(0.0, 1.0);
		let coherent_pan = if coherence > 1.0e-4 { resultant.x / coherence } else { 0.0 };
		let (left, right) = equal_power_pan(coherent_pan);
		image.coherent_left = coherence.sqrt() * left;
		image.coherent_right = coherence.sqrt() * right;
		image.diffuse_left = ((1.0 - coherence) * left_power).sqrt();
		image.diffuse_right = ((1.0 - coherence) * right_power).sqrt();
		image.rear = rear;
		image
	}

	/// Picks a sector for a grain from a uniform random number in [0, 1).
	pub fn choose_sector(&self, uniform: f32) -> usize {
		let mut accumulated = 0.0;
		for (sector, &weight) in self.sector_weights.iter().enumerate() {
			accumulated += weight;
			if uniform < accumulated {
				return sector;
			}
		}
		SECTORS - 1
	}
}

/// Cut-off (Hz) of a low pass approximating atmospheric absorption plus scattering over `distance`.
/// Fits ISO 9613-1 at 20 C / 70 % humidity: about -3 dB at 16 kHz after 10 m, at 8 kHz after
/// 35 m and at 4 kHz after 110 m.
pub fn air_absorption_cutoff(distance: f32) -> f32 {
	20_000.0 / (1.0 + distance.max(0.0) / 12.0).powf(0.85)
}
