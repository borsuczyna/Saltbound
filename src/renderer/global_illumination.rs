//! Heightfield global illumination: a two-level world-space clipmap over the sand heightfield.
//!
//! Level 0 follows the camera at fine resolution, level 1 covers the whole simulation domain.
//! Every frame two compute passes run over both levels:
//! 1. `gi_radiance.comp` shades the outgoing radiance of each texel (sun with heightfield, rock
//!    and carried-sand shadows, water absorption, plus last frame's indirect light),
//! 2. `gi_gather.comp` integrates the cosine-weighted hemisphere slice by slice against the
//!    heightfield: visible sky, bent normal and the radiance of every occluding surface.
//! The gather rotates its slices each frame and blends into a double-buffered history, which the
//! near level reprojects as it scrolls with the camera. A local height change (digging, waves on
//! the bed) discards the history of that texel, so excavations relight immediately.

use ash::vk;
use glam::{Vec2, Vec3};

use crate::config::GiSettings;
use crate::sim::dispatch::{push_wide, Dispatcher};
use crate::vulkan::commands::{submit_once, transition_image};
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::image::ImageDesc;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Image, VulkanContext};

const WORKGROUP_SIZE: u32 = 8;
const LEVELS: u32 = 2;
/// Cache layers per level: two history parities times (irradiance, direction).
const CACHE_LAYERS_PER_LEVEL: u32 = 4;
const GOLDEN_RATIO_FRACTION: f32 = 0.618_034;

pub struct GlobalIllumination {
	pub radiance: Image,
	pub cache: Image,
	settings: GiSettings,
	radiance_pipeline: vk::Pipeline,
	gather_pipeline: vk::Pipeline,
	near_origin: Vec2,
	previous_near_origin: Vec2,
	parity: u32,
	history_valid: bool,
	frame_index: u32,
}

impl GlobalIllumination {
	pub fn new(
		context: &VulkanContext,
		pool: vk::CommandPool,
		descriptors: &GlobalDescriptors,
		settings: GiSettings,
	) -> Self {
		let usage = vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED;
		let format = vk::Format::R16G16B16A16_SFLOAT;
		let size = settings.resolution;
		let radiance = Image::new(context, &ImageDesc::new_2d_array(size, size, LEVELS, format, usage));
		let cache_layers = LEVELS * CACHE_LAYERS_PER_LEVEL;
		let cache = Image::new(context, &ImageDesc::new_2d_array(size, size, cache_layers, format, usage));
		submit_once(context, pool, |command_buffer| {
			for image in [&radiance, &cache] {
				transition_image(context, command_buffer, image, vk::ImageLayout::UNDEFINED, vk::ImageLayout::GENERAL);
			}
		});

		let layout = descriptors.pipeline_layout;
		Self {
			radiance,
			cache,
			settings,
			radiance_pipeline: create_compute_pipeline(context, layout, "gi_radiance.comp"),
			gather_pipeline: create_compute_pipeline(context, layout, "gi_gather.comp"),
			near_origin: Vec2::ZERO,
			previous_near_origin: Vec2::ZERO,
			parity: 0,
			history_valid: false,
			frame_index: 0,
		}
	}

	pub fn invalidate_history(&mut self) {
		self.history_valid = false;
	}

	/// Snaps the near level to the camera and flips the history parity.
	/// Returns the `Globals.giNear` vector: world XZ corner, extent, current parity.
	pub fn begin_frame(&mut self, camera_position: Vec3, enabled: bool) -> [f32; 4] {
		if enabled {
			let extent = self.settings.near_extent;
			let texel = extent / self.settings.resolution as f32;
			let corner = Vec2::new(camera_position.x, camera_position.z) - Vec2::splat(extent * 0.5);
			self.previous_near_origin = self.near_origin;
			self.near_origin = (corner / texel).floor() * texel;
			self.parity ^= 1;
			self.frame_index = self.frame_index.wrapping_add(1);
		} else {
			self.history_valid = false;
		}

		[self.near_origin.x, self.near_origin.y, self.settings.near_extent, self.parity as f32]
	}

	/// Records the radiance and gather passes for both levels.
	pub fn record(&mut self, dispatcher: &Dispatcher, variant: usize) {
		let settings = &self.settings;
		let rotation = (self.frame_index as f32 * GOLDEN_RATIO_FRACTION).fract();
		let previous_parity = (self.parity ^ 1) as f32;
		let constants = push_wide(
			[self.history_valid as u32 as f32, rotation, settings.slices as f32, settings.steps as f32],
			[
				self.previous_near_origin.x,
				self.previous_near_origin.y,
				1.0 / settings.history_frames.max(1.0),
				settings.near_radius,
			],
			[settings.far_radius, previous_parity, 0.0, 0.0],
		);
		let groups = settings.resolution.div_ceil(WORKGROUP_SIZE);
		let dispatch = [groups, groups, LEVELS];

		// Each dispatch ends in a full barrier: the gather reads every radiance texel.
		dispatcher.compute_default(self.radiance_pipeline, variant, &constants, dispatch);
		dispatcher.gpu_mark("radiance");
		dispatcher.compute_default(self.gather_pipeline, variant, &constants, dispatch);
		dispatcher.gpu_mark("gather");
		self.history_valid = true;
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.radiance.destroy(context);
		self.cache.destroy(context);
		unsafe {
			context.device.destroy_pipeline(self.radiance_pipeline, None);
			context.device.destroy_pipeline(self.gather_pipeline, None);
		}
	}
}
