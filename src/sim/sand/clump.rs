//! Held sand clumps: cutting a block out of the detail window, carrying it and releasing it.
//! OWNER: clump agent. Placeholder until implemented.

use super::SandFrame;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::VulkanContext;

pub struct ClumpSystem {}

impl ClumpSystem {
	pub fn new(_context: &VulkanContext, _descriptors: &GlobalDescriptors) -> Self {
		Self {}
	}

	pub fn record(&mut self, _frame: &SandFrame) {}

	pub fn destroy(&self, _context: &VulkanContext) {}
}
