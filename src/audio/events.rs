//! Poisson event streams: turn a layer's level and event rate into individual grains.
//!
//! Independent physical events (bubbles pinching off, foam cells bursting) form a Poisson process.
//! For a rate r (events/s) and grains of energy E_i, the mean output power is r * E[E_i]. Each
//! stream tracks the running mean grain energy and scales amplitudes so that the power equals the
//! layer's target level squared: amplitude_i = level * relative_i / sqrt(r * mean(relative^2 E)).
//! The rate therefore only changes the texture (sparse drips versus a dense fizz), not the
//! loudness. Onsets are spread uniformly inside the control block, so dense streams do not lock
//! to the block rate.

use super::bubbles::{GrainKind, GrainPool, GrainSpec};
use super::dsp::{equal_power_pan, Rng};
use super::control::LayerBlock;

/// One grain proposed by a layer: its waveform, relative amplitude and energy per unit amplitude.
pub struct GrainProposal {
	pub kind: GrainKind,
	pub relative_amplitude: f32,
	pub energy: f32,
}

pub struct EventStream {
	rng: Rng,
	mean_energy: f32,
	/// Random spread (in pan units) around the chosen sector's direction.
	pan_spread: f32,
}

impl EventStream {
	pub fn new(seed: u32, pan_spread: f32) -> Self {
		Self { rng: Rng::new(seed), mean_energy: 0.0, pan_spread }
	}

	pub fn rng(&mut self) -> &mut Rng {
		&mut self.rng
	}

	/// Spawns this block's events. `propose` builds one grain from the stream's random generator.
	pub fn emit(
		&mut self,
		rate: f32,
		level: f32,
		block: &LayerBlock,
		pool: &mut GrainPool,
		mut propose: impl FnMut(&mut Rng) -> GrainProposal,
	) {
		if rate <= 0.0 || level <= 1.0e-7 {
			return;
		}

		let block_samples = block.block_samples;
		let image = block.image;
		let count = self.rng.poisson(rate * block_samples as f32 / block.sample_rate);
		for _ in 0..count {
			let proposal = propose(&mut self.rng);
			let energy = proposal.relative_amplitude * proposal.relative_amplitude * proposal.energy;
			if self.mean_energy <= 0.0 {
				self.mean_energy = energy;
			} else {
				self.mean_energy += (energy - self.mean_energy) * 0.01;
			}

			let amplitude = level * proposal.relative_amplitude / (rate * self.mean_energy).max(1.0e-12).sqrt();
			let sector = image.choose_sector(self.rng.unit());
			let pan = image.sector_pan[sector] + self.pan_spread * self.rng.bipolar();
			let (pan_left, pan_right) = equal_power_pan(pan);
			let delay = (self.rng.unit() * block_samples as f32) as u32;
			pool.spawn(GrainSpec { kind: proposal.kind, amplitude, pan_left, pan_right, delay });
		}
	}
}
