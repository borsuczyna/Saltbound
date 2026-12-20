//! Graphics pipelines and draw recording for sky, terrain and water.

use ash::vk;

use super::particle_draw::ParticleDraw;
use super::terrain_clipmap::{clipmap_constants, record_clipmap_draw};
use super::targets::{RenderTargets, DEPTH_FORMAT, HDR_FORMAT};
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::pipeline::{create_graphics_pipeline, GraphicsDesc};
use crate::vulkan::{descriptors::GlobalDescriptors, VulkanContext};

/// Water mesh layout: camera-centred polar grid with log-spaced rings.
pub const WATER_SEGMENTS: u32 = 512;
pub const WATER_RINGS: u32 = 384;
const WATER_INNER_RADIUS: f32 = 0.3;
const WATER_OUTER_RADIUS: f32 = 24000.0;

pub struct ScenePipelines {
	sky: vk::Pipeline,
	terrain: vk::Pipeline,
	handful: vk::Pipeline,
	rock: vk::Pipeline,
	water: vk::Pipeline,
	particles: ParticleDraw,
}

impl ScenePipelines {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors) -> Self {
		let layout = descriptors.pipeline_layout;
		let colors = [HDR_FORMAT];
		let sky = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("sky.vert", "sky.frag", &colors).with_depth(DEPTH_FORMAT, false, false),
		);
		let terrain = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("terrain.vert", "terrain.frag", &colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let water = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("water.vert", "water.frag", &colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let handful = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("handful.vert", "handful.frag", &colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let rock = create_graphics_pipeline(
			context,
			layout,
			&GraphicsDesc::new("rock.vert", "rock.frag", &colors).with_depth(DEPTH_FORMAT, true, true),
		);
		let particles = ParticleDraw::new(context, descriptors);
		Self { sky, terrain, handful, rock, water, particles }
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in [self.sky, self.terrain, self.handful, self.rock, self.water] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
		self.particles.destroy(context);
	}
}

fn begin_rendering(
	context: &VulkanContext,
	command_buffer: vk::CommandBuffer,
	targets: &RenderTargets,
	clear: bool,
) {
	let load_op = if clear { vk::AttachmentLoadOp::CLEAR } else { vk::AttachmentLoadOp::LOAD };
	let color = vk::RenderingAttachmentInfo::default()
		.image_view(targets.hdr.view)
		.image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
		.load_op(load_op)
		.store_op(vk::AttachmentStoreOp::STORE)
		.clear_value(vk::ClearValue { color: vk::ClearColorValue { float32: [0.0; 4] } });
	let depth = vk::RenderingAttachmentInfo::default()
		.image_view(targets.depth.view)
		.image_layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL)
		.load_op(load_op)
		.store_op(vk::AttachmentStoreOp::STORE)
		.clear_value(vk::ClearValue {
			depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 },
		});
	let extent = vk::Extent2D { width: targets.width, height: targets.height };
	let colors = [color];
	let info = vk::RenderingInfo::default()
		.render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent })
		.layer_count(1)
		.color_attachments(&colors)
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
		resolution: u32,
		show_rock: bool,
		particle_control: vk::Buffer,
	) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		begin_rendering(context, command_buffer, targets, true);
		let none = push([0.0; 4], [0.0; 4]);
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.sky, variant, &none);
		unsafe { context.device.cmd_draw(command_buffer, 3, 1, 0, 0) };

		// Terrain: geometry clipmap, one instanced draw for all levels.
		let _ = resolution;
		let clipmap = clipmap_constants();
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.terrain, variant, &clipmap);
		record_clipmap_draw(context, command_buffer);
		if show_rock {
			dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.rock, variant, &none);
			unsafe { context.device.cmd_draw(command_buffer, 3, 1, 0, 0) };
		}
		self.particles.record(dispatcher, variant, particle_control);
		// Render before the scene copy so submerged parcels refract with the bed.
		dispatcher.bind(vk::PipelineBindPoint::GRAPHICS, self.handful, variant, &none);
		unsafe { context.device.cmd_draw(command_buffer, 6, 128 * 12, 0, 0) };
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
