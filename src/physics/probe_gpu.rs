// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/Probes.ts

//! Asks the GPU about sand and water and brings the answers back without ever waiting. The
//! questions of a frame are answered by three small compute passes after the simulation step
//! (`shaders/physics/probes_*.comp`) and copied into the host buffer of the frame slot; they are
//! read after that slot's fence, two frames later, together with the questions that were asked.

use ash::vk;

use super::probe_port::{
	ProbeAnswers, ProbeQuestions, MAP_SIZE, MAP_STEP, MAP_STRIDE, MAX_POINTS, MAX_RAYS, POINT_STRIDE, QUERY_STRIDE,
	RAY_QUERY_STRIDE, RAY_STRIDE,
};
use crate::renderer::frame_sync::FRAMES_IN_FLIGHT;
use crate::sim::dispatch::{push, Dispatcher};
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Buffer, VulkanContext};

/// Water shallower than this does not stop a ray, metres.
const FILM: f32 = 0.015;
const ROWS: usize = MAP_SIZE / MAP_STEP;
const RAY_FLOATS: usize = MAX_RAYS * RAY_STRIDE;
const MAP_FLOATS: usize = ROWS * MAP_SIZE * MAP_STRIDE;
/// Answers: rays, then the map rows of this frame, then the points.
const POINT_BASE: usize = RAY_FLOATS + MAP_FLOATS;
const ANSWER_BYTES: u64 = ((POINT_BASE + MAX_POINTS * POINT_STRIDE) * 4) as u64;
/// Questions: every ray slot, then the points.
const RAY_QUESTION_FLOATS: usize = MAX_RAYS * RAY_QUERY_STRIDE;
const QUESTION_BYTES: u64 = ((RAY_QUESTION_FLOATS + MAX_POINTS * QUERY_STRIDE) * 4) as u64;
const POINT_GROUP: usize = 64;
const MAP_GROUP: usize = 8;

/// What was asked in a frame slot, kept until its answers are read.
struct Slot {
	host: Buffer,
	asked: Option<(ProbeQuestions, usize)>,
}

pub struct GpuProbes {
	points: vk::Pipeline,
	map: vk::Pipeline,
	rays: vk::Pipeline,
	pub questions: Buffer,
	pub answers: Buffer,
	slots: Vec<Slot>,
	/// First row of the overview map answered by the next frame.
	map_row: usize,
}

impl GpuProbes {
	pub fn new(context: &VulkanContext, pipeline_layout: vk::PipelineLayout) -> Self {
		let questions = Buffer::device_local(
			context,
			QUESTION_BYTES,
			vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
		);
		let answers = Buffer::device_local(
			context,
			ANSWER_BYTES,
			vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC,
		);
		let slots = (0..FRAMES_IN_FLIGHT)
			.map(|_| Slot { host: Buffer::readback(context, ANSWER_BYTES, vk::BufferUsageFlags::TRANSFER_DST), asked: None })
			.collect();
		Self {
			points: create_compute_pipeline(context, pipeline_layout, "probes_points.comp"),
			map: create_compute_pipeline(context, pipeline_layout, "probes_map.comp"),
			rays: create_compute_pipeline(context, pipeline_layout, "probes_rays.comp"),
			questions,
			answers,
			slots,
			map_row: 0,
		}
	}

	/// Answers `questions` with the state of the simulation at this point of the frame and queues
	/// the copy into `slot`.
	pub fn record(&mut self, dispatcher: &Dispatcher, variant: usize, slot: usize, questions: &ProbeQuestions) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		let count = questions.point_count().min(MAX_POINTS);
		let rays = questions.ray_count().min(MAX_RAYS);

		let mut asked = vec![0.0f32; RAY_QUESTION_FLOATS + count * QUERY_STRIDE];
		asked[..rays * RAY_QUERY_STRIDE].copy_from_slice(&questions.rays[..rays * RAY_QUERY_STRIDE]);
		asked[RAY_QUESTION_FLOATS..].copy_from_slice(&questions.points[..count * QUERY_STRIDE]);
		// The frame before may still read the questions.
		memory_barrier(context, command_buffer);
		unsafe { context.device.cmd_update_buffer(command_buffer, self.questions.buffer, 0, bytemuck::cast_slice(&asked)) };
		memory_barrier(context, command_buffer);

		let constants = push(
			[count as f32, rays as f32, self.map_row as f32, 0.0],
			[MAX_RAYS as f32, MAP_SIZE as f32, MAP_STEP as f32, FILM],
		);
		if count > 0 {
			dispatcher.compute_default(self.points, variant, &constants, [count.div_ceil(POINT_GROUP) as u32, 1, 1]);
		}
		if rays > 0 {
			dispatcher.compute_default(self.rays, variant, &constants, [rays as u32, 1, 1]);
		}
		let groups = [MAP_SIZE.div_ceil(MAP_GROUP) as u32, ROWS.div_ceil(MAP_GROUP) as u32, 1];
		dispatcher.compute_default(self.map, variant, &constants, groups);

		let target = &mut self.slots[slot];
		let bytes = ((POINT_BASE + count * POINT_STRIDE) * 4) as u64;
		let region = vk::BufferCopy::default().size(bytes);
		unsafe { context.device.cmd_copy_buffer(command_buffer, self.answers.buffer, target.host.buffer, &[region]) };
		let kept = ProbeQuestions { time: questions.time, points: asked[RAY_QUESTION_FLOATS..].to_vec(), rays: asked[..rays * RAY_QUERY_STRIDE].to_vec() };
		target.asked = Some((kept, self.map_row));
		self.map_row = (self.map_row + 1) % MAP_STEP;
	}

	/// Answers of the frame that last used `slot`. Call only after that slot's fence signalled.
	pub fn collect(&mut self, slot: usize) -> Option<ProbeAnswers> {
		let source = &mut self.slots[slot];
		let (asked, map_first) = source.asked.take()?;
		let count = asked.point_count();
		let data = source.host.read_slice::<f32>(POINT_BASE + count * POINT_STRIDE);
		Some(ProbeAnswers {
			time: asked.time,
			count,
			points: data[POINT_BASE..].to_vec(),
			rays: asked.ray_count(),
			ray_hits: data[..RAY_FLOATS].to_vec(),
			map: data[RAY_FLOATS..POINT_BASE].to_vec(),
			map_first,
			map_step: MAP_STEP,
			map_size: MAP_SIZE,
			queries: asked.points,
			ray_queries: asked.rays,
		})
	}

	pub fn destroy(&self, context: &VulkanContext) {
		unsafe {
			context.device.destroy_pipeline(self.points, None);
			context.device.destroy_pipeline(self.map, None);
			context.device.destroy_pipeline(self.rays, None);
		}
		self.questions.destroy(context);
		self.answers.destroy(context);
		for slot in &self.slots {
			slot.host.destroy(context);
		}
	}
}
