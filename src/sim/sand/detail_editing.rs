//! Edits of the detail window: tool stamps, footprints, rock contact and granular relaxation.
//! OWNER: detail agent. Placeholder until implemented.

use super::SandFrame;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::VulkanContext;

pub struct DetailEditing {}

impl DetailEditing {
	pub fn new(_context: &VulkanContext, _descriptors: &GlobalDescriptors) -> Self {
		Self {}
	}

	pub fn record(&mut self, _frame: &SandFrame) {}

	pub fn destroy(&self, _context: &VulkanContext) {}
}
