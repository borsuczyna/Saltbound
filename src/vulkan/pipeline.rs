//! Compute and graphics pipeline construction (dynamic rendering, no render passes).

use ash::vk;

use super::context::VulkanContext;
use crate::shaders;

pub fn create_shader_module(context: &VulkanContext, name: &str) -> vk::ShaderModule {
	let bytes = shaders::spv(name);
	assert!(bytes.len() % 4 == 0);
	let words: Vec<u32> = bytes
		.chunks_exact(4)
		.map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
		.collect();
	let info = vk::ShaderModuleCreateInfo::default().code(&words);
	unsafe { context.device.create_shader_module(&info, None).unwrap() }
}

/// `name` is the shader file name, e.g. `"sand_avalanche.comp"`.
pub fn create_compute_pipeline(
	context: &VulkanContext,
	layout: vk::PipelineLayout,
	name: &str,
) -> vk::Pipeline {
	let module = create_shader_module(context, name);
	let stage = vk::PipelineShaderStageCreateInfo::default()
		.stage(vk::ShaderStageFlags::COMPUTE)
		.module(module)
		.name(c"main");
	let info = vk::ComputePipelineCreateInfo::default().stage(stage).layout(layout);
	let pipeline = unsafe {
		context
			.device
			.create_compute_pipelines(vk::PipelineCache::null(), &[info], None)
			.map_err(|(_, error)| error)
			.unwrap()[0]
	};
	unsafe { context.device.destroy_shader_module(module, None) };
	pipeline
}

pub struct GraphicsDesc<'a> {
	pub vertex: &'a str,
	pub fragment: &'a str,
	pub color_formats: &'a [vk::Format],
	pub depth_format: vk::Format,
	pub depth_test: bool,
	pub depth_write: bool,
	pub cull_mode: vk::CullModeFlags,
	pub blend: bool,
}

impl<'a> GraphicsDesc<'a> {
	pub fn new(vertex: &'a str, fragment: &'a str, color_formats: &'a [vk::Format]) -> Self {
		Self {
			vertex,
			fragment,
			color_formats,
			depth_format: vk::Format::UNDEFINED,
			depth_test: false,
			depth_write: false,
			cull_mode: vk::CullModeFlags::NONE,
			blend: false,
		}
	}

	pub fn with_depth(mut self, format: vk::Format, test: bool, write: bool) -> Self {
		self.depth_format = format;
		self.depth_test = test;
		self.depth_write = write;
		self
	}

	pub fn with_cull(mut self, mode: vk::CullModeFlags) -> Self {
		self.cull_mode = mode;
		self
	}
}

pub fn create_graphics_pipeline(
	context: &VulkanContext,
	layout: vk::PipelineLayout,
	desc: &GraphicsDesc,
) -> vk::Pipeline {
	let vertex_module = create_shader_module(context, desc.vertex);
	let fragment_module = create_shader_module(context, desc.fragment);
	let stages = [
		vk::PipelineShaderStageCreateInfo::default()
			.stage(vk::ShaderStageFlags::VERTEX)
			.module(vertex_module)
			.name(c"main"),
		vk::PipelineShaderStageCreateInfo::default()
			.stage(vk::ShaderStageFlags::FRAGMENT)
			.module(fragment_module)
			.name(c"main"),
	];
	let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
	let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
		.topology(vk::PrimitiveTopology::TRIANGLE_LIST);
	let viewport_state =
		vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
	let rasterization = vk::PipelineRasterizationStateCreateInfo::default()
		.polygon_mode(vk::PolygonMode::FILL)
		.cull_mode(desc.cull_mode)
		.front_face(vk::FrontFace::COUNTER_CLOCKWISE)
		.line_width(1.0);
	let multisample = vk::PipelineMultisampleStateCreateInfo::default()
		.rasterization_samples(vk::SampleCountFlags::TYPE_1);
	let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::default()
		.depth_test_enable(desc.depth_test)
		.depth_write_enable(desc.depth_write)
		.depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
	let blend_attachment = vk::PipelineColorBlendAttachmentState::default()
		.color_write_mask(vk::ColorComponentFlags::RGBA)
		.blend_enable(desc.blend)
		.src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
		.dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
		.color_blend_op(vk::BlendOp::ADD)
		.src_alpha_blend_factor(vk::BlendFactor::ONE)
		.dst_alpha_blend_factor(vk::BlendFactor::ZERO)
		.alpha_blend_op(vk::BlendOp::ADD);
	let blend_attachments = vec![blend_attachment; desc.color_formats.len()];
	let color_blend =
		vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attachments);
	let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
	let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
	let mut rendering = vk::PipelineRenderingCreateInfo::default()
		.color_attachment_formats(desc.color_formats)
		.depth_attachment_format(desc.depth_format);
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
		context.device.destroy_shader_module(fragment_module, None);
	}
	pipeline
}
