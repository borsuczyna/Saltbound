//! Pipelines of the vegetation: ground, culling and bend compute passes, the view pass (two colour targets
//! like every opaque surface), and depth-only passes into the sun shadow map with a slope-scaled
//! depth bias.

use ash::vk;

use super::resources::SHADOW_FORMAT;
use crate::renderer::targets::{DEPTH_FORMAT, HDR_FORMAT};
use crate::vulkan::pipeline::{create_compute_pipeline, create_graphics_pipeline, create_shader_module, GraphicsDesc};
use crate::vulkan::VulkanContext;

pub struct FloraPipelines {
	pub ground: vk::Pipeline,
	pub cull: vk::Pipeline,
	pub bend: vk::Pipeline,
	pub meshes: vk::Pipeline,
	pub grass: vk::Pipeline,
	pub shadow_meshes: vk::Pipeline,
	pub shadow_grass: vk::Pipeline,
	pub shadow_rocks: vk::Pipeline,
}

/// Depth bias of the shadow passes: constant (depth units) and slope factor.
const PLANT_BIAS: (f32, f32) = (2.0, 2.5);
const ROCK_BIAS: (f32, f32) = (1.5, 2.0);

/// A depth-only pipeline into the shadow map; no fragment shader unless `fragment` is given.
fn create_shadow_pipeline(
	context: &VulkanContext,
	layout: vk::PipelineLayout,
	vertex: &str,
	fragment: Option<&str>,
	bias: (f32, f32),
) -> vk::Pipeline {
	let vertex_module = create_shader_module(context, vertex);
	let fragment_module = fragment.map(|name| create_shader_module(context, name));
	let mut stages = vec![vk::PipelineShaderStageCreateInfo::default()
		.stage(vk::ShaderStageFlags::VERTEX)
		.module(vertex_module)
		.name(c"main")];
	if let Some(module) = fragment_module {
		stages.push(vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(module).name(c"main"));
	}
	let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
	let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
	let viewport_state = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
	let rasterization = vk::PipelineRasterizationStateCreateInfo::default()
		.polygon_mode(vk::PolygonMode::FILL)
		.cull_mode(vk::CullModeFlags::NONE)
		.front_face(vk::FrontFace::COUNTER_CLOCKWISE)
		.depth_bias_enable(true)
		.depth_bias_constant_factor(bias.0)
		.depth_bias_slope_factor(bias.1)
		.line_width(1.0);
	let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
	let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::default()
		.depth_test_enable(true)
		.depth_write_enable(true)
		.depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
	let color_blend = vk::PipelineColorBlendStateCreateInfo::default();
	let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
	let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
	let mut rendering = vk::PipelineRenderingCreateInfo::default().depth_attachment_format(SHADOW_FORMAT);
	let info = vk::GraphicsPipelineCreateInfo::default()
		.stages(&stages)
		.vertex_input_state(&vertex_input)
		.input_assembly_state(&input_assembly)
		.viewport_state(&viewport_state)
		.rasterization_state(&rasterization)
		.multisample_state(&multisample)
		.depth_stencil_state(&depth_stencil)
		.color_blend_state(&color_blend)
		.dynamic_state(&dynamic)
		.layout(layout)
		.push_next(&mut rendering);
	let pipeline = unsafe {
		context
			.device
			.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None)
			.map_err(|(_, error)| error)
			.unwrap()[0]
	};
	unsafe {
		context.device.destroy_shader_module(vertex_module, None);
		if let Some(module) = fragment_module {
			context.device.destroy_shader_module(module, None);
		}
	}
	pipeline
}

impl FloraPipelines {
	pub fn new(context: &VulkanContext, layout: vk::PipelineLayout) -> Self {
		let colors = [HDR_FORMAT, HDR_FORMAT];
		let view = |vertex: &str| {
			create_graphics_pipeline(context, layout, &GraphicsDesc::new(vertex, "flora.frag", &colors).with_depth(DEPTH_FORMAT, true, true))
		};
		Self {
			ground: create_compute_pipeline(context, layout, "flora_ground.comp"),
			cull: create_compute_pipeline(context, layout, "flora_cull.comp"),
			bend: create_compute_pipeline(context, layout, "flora_bend.comp"),
			meshes: view("flora.vert"),
			grass: view("flora_grass.vert"),
			shadow_meshes: create_shadow_pipeline(context, layout, "flora_shadow.vert", None, PLANT_BIAS),
			shadow_grass: create_shadow_pipeline(context, layout, "flora_grass_shadow.vert", None, PLANT_BIAS),
			shadow_rocks: create_shadow_pipeline(context, layout, "sun_shadow_rocks.vert", Some("sun_shadow_rocks.frag"), ROCK_BIAS),
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in [self.ground, self.cull, self.bend, self.meshes, self.grass, self.shadow_meshes, self.shadow_grass, self.shadow_rocks] {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}
