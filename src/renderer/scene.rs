//! Graphics pipelines and draw recording for sky, terrain and water.

use ash::vk;

use super::particle_draw::ParticleDraw;
use super::clump_draw::ClumpDraw;
use super::terrain_clipmap::TerrainClipmap;
use super::targets::{RenderTargets, DEPTH_FORMAT, HDR_FORMAT};
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::pipeline::{create_graphics_pipeline, GraphicsDesc};
use crate::vulkan::{descriptors::GlobalDescriptors, VulkanContext};

/// Water mesh layout: camera-centred polar grid with log-spaced rings. The first ring starts at
/// the point below the camera: any hole there is a disc around the player's feet where the water
/// is not drawn at all (the triangles of the centre fan collapse to one point on one side and
/// are dropped by the rasteriser, which costs nothing).
pub const WATER_SEGMENTS: u32 = 512;
pub const WATER_RINGS: u32 = 384;
const WATER_INNER_RADIUS: f32 = 0.0;
const WATER_OUTER_RADIUS: f32 = 24000.0;

/// Where the terrain clipmap is centred, and the simulated square it covers.
pub struct TerrainView {
	/// Camera position x, z (m), as in `G.camPos`.
	pub camera: glam::Vec2,
	/// Metres per sim cell (`G.sim.z`).
	pub cell: f32,
	/// Metres per side of the simulated square (`G.sim.x`).
	pub domain: f32,
}

pub struct ScenePipelines {
	sky: vk::Pipeline,
	terrain: vk::Pipeline,
	clipmap: TerrainClipmap,
	clumps: ClumpDraw,
	rock: vk::Pipeline,
	/// Rock proxies the camera is inside of (no conservative depth).
	rock_inside: vk::Pipeline,
	scatter: vk::Pipeline,
	water: vk::Pipeline,
	particles: ParticleDraw,
}

impl ScenePipelines {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool, descriptors: &GlobalDescriptors) -> Self {
		let layout = descriptors.pipeline_layout;
		// Opaque shaders also write their indirect light for screen-space ambient occlusion.
		let opaque_colors = [HDR_FORMAT, HDR_FORMAT];
		let water_colors = [HDR_FORMAT];
		let sky = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("sky.vert", "sky.frag", &opaque_colors).with_depth(DEPTH_FORMAT, false, false),
		);
		let terrain = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("terrain.vert", "terrain.frag", &opaque_colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let water = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("water.vert", "water.frag", &water_colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let clumps = ClumpDraw::new(context, layout);
		let rock = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("rock_field.vert", "rock_field.frag", &opaque_colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let rock_inside = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("rock_field.vert", "rock_field_inside.frag", &opaque_colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let scatter = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("scatter.vert", "scatter.frag", &opaque_colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let particles = ParticleDraw::new(context, descriptors);
		let clipmap = TerrainClipmap::new(context, pool);
		Self { sky, terrain, clipmap, clumps, rock, rock_inside, scatter, water, particles }
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in [self.sky, self.terrain, self.rock, self.rock_inside, self.scatter, self.water] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
		self.particles.destroy(context);
		self.clumps.destroy(context);
		self.clipmap.destroy(context);
	}
}

/// The opaque pass clears and writes the HDR and ambient targets; the water pass loads HDR only.
fn begin_rendering(
	context: &VulkanContext,
	command_buffer: vk::CommandBuffer,
	targets: &RenderTargets,
	opaque: bool,
) {
	let load_op = if opaque { vk::AttachmentLoadOp::CLEAR } else { vk::AttachmentLoadOp::LOAD };
	let clear_color = vk::ClearValue { color: vk::ClearColorValue { float32: [0.0; 4] } };
	let color = vk::RenderingAttachmentInfo::default()
		.image_view(targets.hdr.view)
		.image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
		.load_op(load_op)
		.store_op(vk::AttachmentStoreOp::STORE)
		.clear_value(clear_color);
	let ambient = vk::RenderingAttachmentInfo::default()
		.image_view(targets.ambient.view)
		.image_layout(vk::ImageLayout::GENERAL)
		.load_op(vk::AttachmentLoadOp::CLEAR)
		.store_op(vk::AttachmentStoreOp::STORE)
		.clear_value(clear_color);
	let depth = vk::RenderingAttachmentInfo::default()
		.image_view(targets.depth.view)
		.image_layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL)
		.load_op(load_op)
		.store_op(vk::AttachmentStoreOp::STORE)
		.clear_value(vk::ClearValue {
			depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 },
		});
	let extent = vk::Extent2D { width: targets.width, height: targets.height };
	let opaque_colors = [color, ambient];
	let water_colors = [color];
	let colors: &[vk::RenderingAttachmentInfo] = if opaque { &opaque_colors } else { &water_colors };
	let info = vk::RenderingInfo::default()
		.render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent })
		.layer_count(1)
		.color_attachments(colors)
		.depth_attachment(&depth);
	unsafe {
		context.device.cmd_begin_rendering(command_buffer, &info);
		let viewport = vk::Viewport {
			x: 0.0,
			y: 0.0,
			width: targets.width as f32,
			height: targets.height as f32,
			min_depth: 0.0,
			max_depth: 1.0,
		};
		context.device.cmd_set_viewport(command_buffer, 0, &[viewport]);
		context.device.cmd_set_scissor(command_buffer, 0, &[vk::Rect2D { offset: vk::Offset2D::default(), extent }]);
	}
}

impl ScenePipelines {
	/// Opaque pass: sky background followed by the terrain clipmap.
	pub fn record_opaque(
		&self,
		dispatcher: &Dispatcher,
		targets: &RenderTargets,
		variant: usize,
		terrain: &TerrainView,
		show_rock: bool,
		particle_control: vk::Buffer,
	) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		begin_rendering(context, command_buffer, targets, true);
		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.sky, variant, &none);
		unsafe { context.device.cmd_draw(command_buffer, 3, 1, 0, 0) };
		dispatcher.gpu_mark("sky");

		// Terrain: geometry clipmap, one indexed draw per level (marks terrain/level_k).
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.terrain, variant, &none);
		self.clipmap.record(dispatcher, terrain.camera, terrain.cell, terrain.domain);
		// One instanced proxy per 32 cm cell. Cull and place against the live bed in scatter.vert.
		let grid = 48;
		let scatter = push([grid as f32, 0.0, 0.0, 0.0], [0.0; 4]);
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.scatter, variant, &scatter);
		unsafe { context.device.cmd_draw(command_buffer, 6, grid * grid, 0, 0) };
		dispatcher.gpu_mark("scatter");
		if show_rock {
			// Rock field: one proxy box per instance, ray-marched in the fragment shader; boxes the
			// camera is outside of first (early depth), then the ones around the camera.
			let instances = super::rocks::MAX_INSTANCES as u32;
			for (pipeline, pass) in [(self.rock, 0.0), (self.rock_inside, 1.0)] {
				dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, pipeline, variant, &push([pass, 0.0, 0.0, 0.0], [0.0; 4]));
				unsafe { context.device.cmd_draw(command_buffer, super::rocks::PROXY_VERTICES, instances, 0, 0) };
			}
			dispatcher.gpu_mark("rocks");
		}
		self.particles.record(dispatcher, variant, particle_control);
		dispatcher.gpu_mark("sand_particles");
		// Held sand clumps, before the scene copy so they refract through water like the bed.
		self.clumps.record(dispatcher, variant);
		dispatcher.gpu_mark("sand_clumps");
		unsafe { context.device.cmd_end_rendering(command_buffer) };
	}

	/// Transparent water pass drawn over the copied opaque scene.
	pub fn record_water(&self, dispatcher: &Dispatcher, targets: &RenderTargets, variant: usize) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		begin_rendering(context, command_buffer, targets, false);
		let constants = push(
			[WATER_SEGMENTS as f32, WATER_RINGS as f32, WATER_INNER_RADIUS, WATER_OUTER_RADIUS],
			[0.0; 4],
		);
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.water, variant, &constants);
		unsafe {
			context.device.cmd_draw(command_buffer, WATER_SEGMENTS * WATER_RINGS * 6, 1, 0, 0);
			context.device.cmd_end_rendering(command_buffer);
		}
	}
}
