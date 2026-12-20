//! GPU side of the vegetation (palms, shrubs, grass) and of the sun shadow map.
//!
//! Per frame, before the simulation (`record_prepare`):
//! 1. the frame state (shadow projection, frustum, levels of detail, wind, player) and the draw
//!    template with zero instance counts are written into binding 184 (vkCmdUpdateBuffer),
//! 2. the bend field follows wind, feet, rocks and the swash (`flora_bend.comp`),
//! 3. low plants settle with the sand, or are uprooted and topple where it was dug away from
//!    under them; shrubs and tussocks near the camera fall apart instead and are read back
//!    (`flora_ground.comp`, `broken`),
//! 4. every instance is culled for the view and the sun and sorted into the draws of its model
//!    and level (`flora_cull.comp`),
//! 5. the plants are drawn into layer 0 of the shadow map; the rocks keep layers 1 and 2 with
//!    their own projection and are only redrawn where one moved, or band by band when that
//!    projection changed (`rock_shadow.rs`, `sun_shadow_rocks.vert/frag`).
//!
//! After the opaque pass (`record_draw`) the plants are drawn into the same targets with two
//! indexed indirect calls (meshes, grass). See docs/flora.md.

mod bark_textures;
mod broken;
mod canopy;
mod draws;
pub mod gpu_layout;
mod pipelines;
mod resources;
mod rock_shadow;
mod shadow_fit;

use ash::vk;
use glam::{Vec2, Vec3};

use super::targets::RenderTargets;
use super::{FrameInput, Renderer};
use crate::config::FloraSettings;
use crate::renderer::rocks::RockBounds;
use crate::sim::dispatch::{push, push_full, Dispatcher};
use crate::vulkan::commands::{memory_barrier, transition_raw};
use crate::vulkan::upload::fill_image;
use crate::vulkan::VulkanContext;
use crate::world::flora::broken::BrokenPlant;
use crate::world::flora::{FloraLibrary, FloraPlanting};
use broken::BrokenReadback;
use draws::{DrawLayout, DrawRange};
use gpu_layout::{gpu_instance, gpu_model, FrameHeader, BEND_CELLS, BEND_CELL_SIZE, MAX_INSTANCES, MAX_MODELS};
use pipelines::FloraPipelines;
use rock_shadow::{RockShadowJob, RockShadowLayers, ROCK_SNAPPING};
use shadow_fit::{fit_shadow, frustum_planes, ShadowFit, PLANT_SNAPPING};

pub use resources::FloraResources;

/// Ratios of distance to plant height where the levels switch (swash Flora.ts), and the share of
/// each step crossfaded by dithering.
const LEVEL_SWITCH: [f32; 2] = [2.4, 6.5];
const LEVEL_BAND: f32 = 0.18;
/// Near tussocks up to this distance (m), far ones beyond.
const GRASS_NEAR: f32 = 12.0;
const GRASS_SHADOW_DISTANCE: f32 = 18.0;
/// Beyond this distance shadow casters drop to the coarsest level.
const SHADOW_LEVEL_DISTANCE: f32 = 30.0;
const PLAYER_RADIUS: f32 = 0.45;
const PLAYER_HEIGHT: f32 = 1.75;
/// Speed of the wind's gust pattern per unit of force (m/s).
const GUST_SPEED: f32 = 4.5;

pub struct FloraRenderer {
	pub resources: FloraResources,
	pipelines: FloraPipelines,
	broken: BrokenReadback,
	layout: Option<DrawLayout>,
	instance_count: u32,
	geometry_uploaded: bool,
	/// What the rock layers of the shadow map hold and what to redraw.
	rock_shadow: RockShadowLayers,
	previous_feet: Option<Vec3>,
	gust_drift: f32,
}

impl FloraRenderer {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, layout: vk::PipelineLayout) -> Self {
		Self {
			resources: FloraResources::new(context, pool, 2048),
			pipelines: FloraPipelines::new(context, layout),
			broken: BrokenReadback::new(context),
			layout: None,
			instance_count: 0,
			geometry_uploaded: false,
			rock_shadow: RockShadowLayers::default(),
			previous_feet: None,
			gust_drift: 0.0,
		}
	}

	/// The rocks were replaced: their layers of the shadow map are redrawn entirely.
	pub fn invalidate_rocks(&mut self) {
		self.rock_shadow.invalidate();
	}

	/// Rocks moved: their shadow is redrawn where they were and where they are.
	pub fn rocks_moved(&mut self, moved: &[RockBounds]) {
		self.rock_shadow.rocks_moved(moved);
	}

	/// Uploads the geometry (first call), the instances and the canopy map. Blocking; the device
	/// must be idle. Returns true when buffers or images were replaced (descriptors to rewrite).
	pub fn plant(
		&mut self,
		context: &VulkanContext,
		pool: vk::CommandPool,
		library: &FloraLibrary,
		planting: &FloraPlanting,
		settings: &FloraSettings,
		domain_size: f32,
	) -> bool {
		let mut replaced = false;
		assert!(library.models.len() <= MAX_MODELS, "too many plant models");
		if !self.geometry_uploaded {
			let vertices: &[u8] = bytemuck::cast_slice(&library.vertices);
			let indices: &[u8] = bytemuck::cast_slice(&library.indices);
			self.resources.set_geometry(context, pool, vertices, indices);
			let models: Vec<_> = library.models.iter().enumerate().map(|(index, model)| gpu_model(index, model, library.models.len())).collect();
			resources::upload(context, pool, &self.resources.models, bytemuck::cast_slice(&models));
			self.geometry_uploaded = true;
			replaced = true;
		}
		let resolution = settings.shadow_resolution.clamp(512, 4096);
		if resolution != self.resources.shadow.resolution {
			self.resources.resize_shadow(context, pool, resolution);
			replaced = true;
		}
		self.rock_shadow.invalidate();

		let mut plants = planting.plants.clone();
		plants.sort_by_key(|plant| plant.model);
		plants.truncate(MAX_INSTANCES);
		let mut counts = vec![0u32; library.models.len()];
		for plant in &plants {
			counts[plant.model as usize] += 1;
		}
		let instances: Vec<_> = plants.iter().map(gpu_instance).collect();
		resources::upload(context, pool, &self.resources.instances, bytemuck::cast_slice(&instances));
		self.resources.clear_ground(context, pool);
		self.layout = Some(DrawLayout::new(library, &counts));
		self.instance_count = plants.len() as u32;
		let canopy = canopy::canopy_texels(library, &plants, domain_size);
		fill_image(context, pool, &self.resources.canopy, &canopy);
		replaced
	}

	fn header(&mut self, input: &FrameInput, fit: &ShadowFit, rock_layer: bool, active: bool, frame_index: u32) -> FrameHeader {
		let settings = &input.flora;
		let feet = input.footing.feet;
		let dt = input.dt.max(1.0e-4);
		let velocity = self.previous_feet.map_or(Vec3::ZERO, |previous| ((feet - previous) / dt).clamp_length_max(8.0));
		self.previous_feet = Some(feet);
		let force = settings.wind.clamp(0.0, 2.0);
		self.gust_drift = (self.gust_drift + input.dt * GUST_SPEED * force) % 10_000.0;
		let wind = crate::world::dunes::WIND_DIRECTION.normalize();
		let camera = input.camera_position;
		let (rock_layer_index, rock_view_proj) = self.rock_shadow.front().unwrap_or((rock_shadow::ROCK_LAYERS[0], fit.view_proj));
		let corner = ((Vec2::new(camera.x, camera.z) / BEND_CELL_SIZE).floor() - Vec2::splat(BEND_CELLS as f32 * 0.5)) * BEND_CELL_SIZE;
		FrameHeader {
			shadow_view_proj: fit.view_proj.to_cols_array(),
			shadow_params: [fit.half_extent, fit.texel, (active && settings.shadows) as u32 as f32, rock_layer as u32 as f32],
			frustum: frustum_planes(input.proj * input.view),
			view: [camera.x, camera.y, camera.z, settings.draw_distance],
			lod: [LEVEL_SWITCH[0], LEVEL_SWITCH[1], LEVEL_BAND, settings.detail.max(0.1)],
			wind: [wind.x, wind.y, force, self.gust_drift],
			clock: [input.time, input.dt, (frame_index % 4096) as f32, active as u32 as f32],
			bend: [corner.x, corner.y, BEND_CELL_SIZE, BEND_CELLS as f32],
			player: [feet.x, feet.y, feet.z, PLAYER_RADIUS],
			player_velocity: [velocity.x, velocity.y, velocity.z, PLAYER_HEIGHT],
			counts: [self.instance_count as f32, MAX_MODELS as f32, SHADOW_LEVEL_DISTANCE, settings.shadow_level.min(2) as f32],
			grass: [GRASS_NEAR, settings.grass_distance, if settings.grass_shadows { GRASS_SHADOW_DISTANCE } else { 0.0 }, 0.0],
			rock_shadow_view_proj: rock_view_proj.to_cols_array(),
			rock_shadow: [rock_layer_index as f32, 0.0, 0.0, 0.0],
		}
	}

	/// The shrubs and tussocks that fell apart in the frame that last used `slot`. Call after its
	/// fence signalled.
	pub fn collect_broken(&mut self, slot: usize) -> Vec<BrokenPlant> {
		self.broken.collect(slot)
	}

	/// Frame state, bend field, culling and the shadow map. Run before the simulation and the GI.
	pub fn record_prepare(&mut self, dispatcher: &Dispatcher, variant: usize, input: &FrameInput, frame_index: u32, slot: usize) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		let settings = input.flora;
		let active = settings.enabled && self.instance_count > 0 && self.layout.is_some();
		let forward = -input.view.inverse().z_axis.truncate();
		let resolution = self.resources.shadow.resolution;
		let fit = fit_shadow(input.camera_position, forward, input.sun_direction, settings.shadow_extent, resolution, PLANT_SNAPPING);
		let rock_layer = settings.enabled && settings.shadows && input.rock.is_some();
		// Decided before the frame state is written: it names the finished rock layer.
		let rock_jobs = if rock_layer {
			let rock_fit = fit_shadow(input.camera_position, forward, input.sun_direction, settings.shadow_extent, resolution, ROCK_SNAPPING);
			self.rock_shadow.plan(rock_fit, resolution)
		} else {
			self.rock_shadow.invalidate();
			Vec::new()
		};
		let header = self.header(input, &fit, rock_layer, active, frame_index);

		let mut bytes = bytemuck::bytes_of(&header).to_vec();
		if let Some(layout) = &self.layout {
			bytes.extend_from_slice(layout.bytes());
		}
		// The previous frame may still read the draws.
		memory_barrier(context, command_buffer);
		unsafe { context.device.cmd_update_buffer(command_buffer, self.resources.frame.buffer, 0, &bytes) };
		memory_barrier(context, command_buffer);
		dispatcher.gpu_mark("upload");

		let none = push([0.0; 4], [0.0; 4]);
		if active {
			let groups = BEND_CELLS / 8;
			let instance_groups = self.instance_count.div_ceil(64);
			dispatcher.compute_default(self.pipelines.bend, variant, &none, [groups, groups, 1]);
			dispatcher.gpu_mark("bend");
			self.broken.record_clear(context, command_buffer, &self.resources.broken);
			memory_barrier(context, command_buffer);
			dispatcher.compute_default(self.pipelines.ground, variant, &none, [instance_groups, 1, 1]);
			self.broken.record_copy(context, command_buffer, &self.resources.broken, slot);
			memory_barrier(context, command_buffer);
			dispatcher.gpu_mark("ground");
			dispatcher.compute_default(self.pipelines.cull, variant, &none, [instance_groups, 1, 1]);
			dispatcher.gpu_mark("cull");
			if settings.shadows {
				self.record_plant_shadows(dispatcher, variant);
				dispatcher.gpu_mark("plant_shadows");
			}
		}
		for job in &rock_jobs {
			self.record_rock_shadows(dispatcher, variant, job);
		}
		dispatcher.gpu_mark("rock_shadows");
	}

	/// Starts depth-only rendering into one layer, cleared (`clear`) or keeping what it holds.
	fn begin_shadow_layer(&self, context: &VulkanContext, command_buffer: vk::CommandBuffer, layer: usize, clear: bool) {
		let shadow = &self.resources.shadow;
		transition_raw(
			context,
			command_buffer,
			shadow.image.image,
			layer_range(layer),
			vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
			vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
		);
		let depth = vk::RenderingAttachmentInfo::default()
			.image_view(shadow.layers[layer])
			.image_layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL)
			.load_op(if clear { vk::AttachmentLoadOp::CLEAR } else { vk::AttachmentLoadOp::LOAD })
			.store_op(vk::AttachmentStoreOp::STORE)
			.clear_value(vk::ClearValue { depth_stencil: FAR_DEPTH });
		let extent = vk::Extent2D { width: shadow.resolution, height: shadow.resolution };
		let info = vk::RenderingInfo::default()
			.render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent })
			.layer_count(1)
			.depth_attachment(&depth);
		unsafe {
			context.device.cmd_begin_rendering(command_buffer, &info);
			set_viewport(context, command_buffer, extent);
		}
	}

	fn end_shadow_layer(&self, context: &VulkanContext, command_buffer: vk::CommandBuffer, layer: usize) {
		unsafe { context.device.cmd_end_rendering(command_buffer) };
		transition_raw(
			context,
			command_buffer,
			self.resources.shadow.image.image,
			layer_range(layer),
			vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
			vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
		);
	}

	fn draw_indirect(&self, dispatcher: &Dispatcher, variant: usize, pipeline: vk::Pipeline, range: DrawRange) {
		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, pipeline, variant, &none);
		unsafe {
			let device = &dispatcher.context.device;
			device.cmd_bind_index_buffer(dispatcher.command_buffer, self.resources.indices.buffer, 0, vk::IndexType::UINT32);
			device.cmd_draw_indexed_indirect(dispatcher.command_buffer, self.resources.frame.buffer, range.offset, range.count, gpu_layout::DRAW_STRIDE);
		}
	}

	fn record_plant_shadows(&self, dispatcher: &Dispatcher, variant: usize) {
		let Some(layout) = &self.layout else { return };
		let context = dispatcher.context;
		self.begin_shadow_layer(context, dispatcher.command_buffer, 0, true);
		self.draw_indirect(dispatcher, variant, self.pipelines.shadow_meshes, layout.shadow_meshes());
		self.draw_indirect(dispatcher, variant, self.pipelines.shadow_grass, layout.shadow_grass());
		self.end_shadow_layer(context, dispatcher.command_buffer, 0);
	}

	/// The rocks into the rectangles of one job, each cleared first (scissored draws).
	fn record_rock_shadows(&self, dispatcher: &Dispatcher, variant: usize, job: &RockShadowJob) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		let layer = job.layer as usize;
		self.begin_shadow_layer(context, command_buffer, layer, false);
		let [c0, c1, c2, c3] = job.view_proj.to_cols_array_2d();
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.pipelines.shadow_rocks, variant, &push_full(c0, c1, c2, c3));
		let instances = crate::renderer::rocks::MAX_INSTANCES as u32;
		for rect in &job.rects {
			let area = vk::Rect2D {
				offset: vk::Offset2D { x: rect.x0 as i32, y: rect.y0 as i32 },
				extent: vk::Extent2D { width: rect.x1 - rect.x0, height: rect.y1 - rect.y0 },
			};
			let clear = vk::ClearAttachment {
				aspect_mask: vk::ImageAspectFlags::DEPTH,
				color_attachment: 0,
				clear_value: vk::ClearValue { depth_stencil: FAR_DEPTH },
			};
			let clear_rect = vk::ClearRect { rect: area, base_array_layer: 0, layer_count: 1 };
			unsafe {
				context.device.cmd_set_scissor(command_buffer, 0, &[area]);
				context.device.cmd_clear_attachments(command_buffer, &[clear], &[clear_rect]);
				context.device.cmd_draw(command_buffer, crate::renderer::rocks::PROXY_VERTICES, instances, 0, 0);
			}
		}
		self.end_shadow_layer(context, command_buffer, layer);
	}

	/// The plants into the opaque targets, after the opaque pass (depth test against it).
	pub fn record_draw(&self, dispatcher: &Dispatcher, targets: &RenderTargets, variant: usize, settings: &FloraSettings) {
		let Some(layout) = &self.layout else { return };
		if !settings.enabled || self.instance_count == 0 {
			return;
		}
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		let load = |view: vk::ImageView, layout: vk::ImageLayout| {
			vk::RenderingAttachmentInfo::default()
				.image_view(view)
				.image_layout(layout)
				.load_op(vk::AttachmentLoadOp::LOAD)
				.store_op(vk::AttachmentStoreOp::STORE)
		};
		let colors = [
			load(targets.hdr.view, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
			load(targets.ambient.view, vk::ImageLayout::GENERAL),
		];
		let depth = load(targets.depth.view, vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL);
		let extent = vk::Extent2D { width: targets.width, height: targets.height };
		let info = vk::RenderingInfo::default()
			.render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent })
			.layer_count(1)
			.color_attachments(&colors)
			.depth_attachment(&depth);
		unsafe {
			context.device.cmd_begin_rendering(command_buffer, &info);
			set_viewport(context, command_buffer, extent);
		}
		self.draw_indirect(dispatcher, variant, self.pipelines.meshes, layout.view_meshes());
		self.draw_indirect(dispatcher, variant, self.pipelines.grass, layout.view_grass());
		unsafe { context.device.cmd_end_rendering(command_buffer) };
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.pipelines.destroy(context);
		self.broken.destroy(context);
		self.resources.destroy(context);
	}
}

/// Depth of "nothing here": lit.
const FAR_DEPTH: vk::ClearDepthStencilValue = vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 };

fn layer_range(layer: usize) -> vk::ImageSubresourceRange {
	vk::ImageSubresourceRange {
		aspect_mask: vk::ImageAspectFlags::DEPTH,
		base_mip_level: 0,
		level_count: 1,
		base_array_layer: layer as u32,
		layer_count: 1,
	}
}

unsafe fn set_viewport(context: &VulkanContext, command_buffer: vk::CommandBuffer, extent: vk::Extent2D) {
	let viewport = vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 };
	unsafe {
		context.device.cmd_set_viewport(command_buffer, 0, &[viewport]);
		context.device.cmd_set_scissor(command_buffer, 0, &[vk::Rect2D { offset: vk::Offset2D::default(), extent }]);
	}
}

impl Renderer {
	/// Plants the island (blocking: waits for the GPU). `library` is uploaded on the first call.
	/// The plant models were built again: upload their geometry with the next planting.
	pub fn invalidate_flora_geometry(&mut self) {
		self.flora.geometry_uploaded = false;
	}

	pub fn set_flora(&mut self, library: &FloraLibrary, planting: &FloraPlanting, settings: &FloraSettings) {
		unsafe { self.context.device.device_wait_idle().unwrap() };
		let replaced = self.flora.plant(&self.context, self.pool, library, planting, settings, self.domain_size);
		if replaced {
			self.write_descriptors();
		}
	}
}
