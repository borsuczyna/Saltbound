//! Granular sand particles: flight, sliding over rocks, residue and deposition.
//! OWNER: particle agent. Placeholder until implemented.

use super::SandFrame;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::VulkanContext;

pub struct ParticleSystem {}

impl ParticleSystem {
	pub fn new(_context: &VulkanContext, _descriptors: &GlobalDescriptors) -> Self {
		Self {}
	}

	pub fn record(&mut self, _frame: &SandFrame) {}

	pub fn destroy(&self, _context: &VulkanContext) {}
}
