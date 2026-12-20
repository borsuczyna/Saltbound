//! Photographed coconut palm bark (bindings 202-204): one CC0 scan (assets/flora, see
//! assets/flora/LICENSES.md) decoded at startup, filtered into mip chains, block compressed and
//! uploaded as one-layer texture arrays by the forest floor loader. shaders/flora/flora_bark.glsl
//! wraps it round the trunks, its leaf-scar rings laid onto the modelled ones.

use ash::vk;

use crate::renderer::litter::floor::{create_sampler, encode_set, upload_maps};
use crate::vulkan::{Image, VulkanContext};

/// Poly Haven palm_tree_bark, squeezed to half its height (tools/bark_textures.py).
const PALM_BARK_ALBEDO: &[u8] = include_bytes!("../../../assets/flora/palm_bark/albedo.jpg");
const PALM_BARK_NORMAL: &[u8] = include_bytes!("../../../assets/flora/palm_bark/normal.jpg");
const PALM_BARK_SURFACE: &[u8] = include_bytes!("../../../assets/flora/palm_bark/surface.jpg");

pub struct BarkTextures {
	/// BC3 sRGB: colour and height (binding 202).
	pub albedo: Image,
	/// BC5: tangent normal x, y (binding 203).
	pub normal: Image,
	/// BC5: roughness, ambient occlusion (binding 204).
	pub surface: Image,
	/// Trilinear, 8x anisotropic, repeating.
	pub sampler: vk::Sampler,
}

impl BarkTextures {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool) -> Self {
		let started = std::time::Instant::now();
		let encoded = [encode_set(PALM_BARK_ALBEDO, PALM_BARK_NORMAL, PALM_BARK_SURFACE)];
		let (albedo, normal, surface) = upload_maps(context, pool, &encoded);
		println!("[flora] palm bark ready in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
		Self { albedo, normal, surface, sampler: create_sampler(context) }
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for image in [&self.albedo, &self.normal, &self.surface] {
			image.destroy(context);
		}
		unsafe { context.device.destroy_sampler(self.sampler, None) };
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The embedded scan decodes into a full mip chain with the pale grey-brown of a weathered
	/// coconut trunk (no black or white image, no saturated colour).
	#[test]
	fn embedded_bark_decodes() {
		let layer = encode_set(PALM_BARK_ALBEDO, PALM_BARK_NORMAL, PALM_BARK_SURFACE);
		let m = layer.means;
		assert!(m.color.iter().all(|c| (0.08..0.6).contains(c)), "colour {:?}", m.color);
		let spread = m.color.iter().cloned().fold(0.0f32, f32::max) - m.color.iter().cloned().fold(1.0f32, f32::min);
		assert!(spread < 0.12, "bark colour too saturated {:?}", m.color);
		assert!((0.2..0.8).contains(&m.height) && (0.3..1.0).contains(&m.roughness), "{m:?}");
	}
}
