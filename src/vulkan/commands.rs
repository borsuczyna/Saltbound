//! Command pool helpers, one-shot submission and barrier utilities.

use ash::vk;

use super::context::VulkanContext;
use super::image::Image;

pub fn create_command_pool(context: &VulkanContext) -> vk::CommandPool {
	let info = vk::CommandPoolCreateInfo::default()
		.queue_family_index(context.queue_family)
		.flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
	unsafe { context.device.create_command_pool(&info, None).unwrap() }
}

/// Records and submits a command buffer, blocking until it completes. Startup only.
pub fn submit_once(
	context: &VulkanContext,
	pool: vk::CommandPool,
	record: impl FnOnce(vk::CommandBuffer),
) {
	unsafe {
		let allocate_info = vk::CommandBufferAllocateInfo::default()
			.command_pool(pool)
			.level(vk::CommandBufferLevel::PRIMARY)
			.command_buffer_count(1);
		let command_buffer = context.device.allocate_command_buffers(&allocate_info).unwrap()[0];
		let begin_info =
			vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
		context.device.begin_command_buffer(command_buffer, &begin_info).unwrap();
		record(command_buffer);
		context.device.end_command_buffer(command_buffer).unwrap();
		let buffers = [command_buffer];
		let submit = vk::SubmitInfo::default().command_buffers(&buffers);
		context.device.queue_submit(context.queue, &[submit], vk::Fence::null()).unwrap();
		context.device.queue_wait_idle(context.queue).unwrap();
		context.device.free_command_buffers(pool, &buffers);
	}
}

/// Full memory barrier between compute / graphics work. Simple and always correct;
/// the simulation passes are bandwidth-bound so finer barriers would gain little.
pub fn memory_barrier(context: &VulkanContext, command_buffer: vk::CommandBuffer) {
	let barrier = vk::MemoryBarrier2::default()
		.src_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
		.src_access_mask(vk::AccessFlags2::MEMORY_WRITE)
		.dst_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
		.dst_access_mask(vk::AccessFlags2::MEMORY_READ | vk::AccessFlags2::MEMORY_WRITE);
	let barriers = [barrier];
	let dependency = vk::DependencyInfo::default().memory_barriers(&barriers);
	unsafe { context.device.cmd_pipeline_barrier2(command_buffer, &dependency) };
}

/// Transitions an image between layouts using a conservative all-commands barrier.
pub fn transition_image(
	context: &VulkanContext,
	command_buffer: vk::CommandBuffer,
	image: &Image,
	old_layout: vk::ImageLayout,
	new_layout: vk::ImageLayout,
) {
	transition_raw(context, command_buffer, image.image, image.subresource_range(), old_layout, new_layout);
}

pub fn transition_raw(
	context: &VulkanContext,
	command_buffer: vk::CommandBuffer,
	image: vk::Image,
	range: vk::ImageSubresourceRange,
	old_layout: vk::ImageLayout,
	new_layout: vk::ImageLayout,
) {
	let barrier = vk::ImageMemoryBarrier2::default()
		.src_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
		.src_access_mask(vk::AccessFlags2::MEMORY_WRITE)
		.dst_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
		.dst_access_mask(vk::AccessFlags2::MEMORY_READ | vk::AccessFlags2::MEMORY_WRITE)
		.old_layout(old_layout)
		.new_layout(new_layout)
		.image(image)
		.subresource_range(range);
	let barriers = [barrier];
	let dependency = vk::DependencyInfo::default().image_memory_barriers(&barriers);
	unsafe { context.device.cmd_pipeline_barrier2(command_buffer, &dependency) };
}
