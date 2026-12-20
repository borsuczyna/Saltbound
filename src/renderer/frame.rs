//! Recording and submission of a single frame.

use ash::vk;

use super::frame_sync::FRAMES_IN_FLIGHT;
use super::globals::{Globals, GlobalsInput, GLOBALS_STRIDE};
use super::post::PostSettings;
use super::readback::{record_copies, WINDOW_SIZE};
use super::{Feedback, FrameInput, Renderer, WindowUpdate};
use crate::sim::dispatch::Dispatcher;
use crate::sim::solver::SandScene;
use crate::vulkan::commands::{memory_barrier, transition_image, transition_raw};
use crate::vulkan::swapchain::Swapchain;

const FIXED_POINT_SCALE: f32 = 1.0e-6;

impl Renderer {
	/// Renders one frame. Returns feedback from the frame that previously used this slot.
	pub fn render(&mut self, input: &FrameInput, gui: Option<&imgui::DrawData>) -> Feedback {
		let slot = self.frame_slot;
		let fence_wait = crate::profile_wait!("gpu_fence_wait");
		unsafe {
			self.context.device.wait_for_fences(&[self.frames[slot].in_flight], true, u64::MAX).unwrap();
		}
		drop(fence_wait);
		let readbacks = crate::profile!("readbacks");
		let mut feedback = self.collect_feedback(slot);
		drop(readbacks);
		let planning = crate::profile!("simulation_plan");
		let sand = crate::sim::solver::SandPlan { footing: input.footing, mounds: &input.sand_mounds, rocks: input.rock.is_some() };
		self.simulation.plan(simulation_dt(input), &input.environment, &input.tool, &sand);
		drop(planning);
		let readbacks = crate::profile!("readbacks");
		feedback.acoustics = self.acoustics.collect(slot); // ---- Audio ----
		feedback.probe_answers = self.probes.collect(slot); // ---- Body probes ----
		feedback.litter_pick = self.litter.collect(slot); // ---- Ground cover ----
		feedback.broken_plants = self.flora.collect_broken(slot); // ---- Vegetation ----
		drop(readbacks);

		let acquire_wait = crate::profile_wait!("swapchain_acquire");
		let acquired = unsafe {
			self.context.swapchain_loader.acquire_next_image(
				self.swapchain.handle,
				u64::MAX,
				self.frames[slot].image_available,
				vk::Fence::null(),
			)
		};
		let image_index = match acquired {
			Ok((index, _)) => index,
			Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
				let extent = self.swapchain.extent;
				self.resize(extent.width, extent.height);
				return feedback;
			}
			Err(error) => panic!("acquire failed: {error:?}"),
		};
		drop(acquire_wait);
		unsafe { self.context.device.reset_fences(&[self.frames[slot].in_flight]).unwrap() };

		let mode = (input.global_illumination, input.rock.is_some());
		if mode != self.lighting_mode {
			self.taa.invalidate_history();
			self.lighting_mode = mode;
		}
		self.upload_globals(slot, input);
		self.record(slot, image_index as usize, input, gui);

		let submit_scope = crate::profile!("queue_submit");
		let command_buffers = [self.frames[slot].command_buffer];
		let wait_semaphores = [self.frames[slot].image_available];
		let wait_stages = [vk::PipelineStageFlags::ALL_COMMANDS];
		let signal_semaphores = [self.render_finished[image_index as usize]];
		let submit = vk::SubmitInfo::default()
			.wait_semaphores(&wait_semaphores)
			.wait_dst_stage_mask(&wait_stages)
			.command_buffers(&command_buffers)
			.signal_semaphores(&signal_semaphores);
		unsafe {
			self.context.device.queue_submit(self.context.queue, &[submit], self.frames[slot].in_flight).unwrap();
		}
		drop(submit_scope);

		let swapchains = [self.swapchain.handle];
		let image_indices = [image_index];
		let present = vk::PresentInfoKHR::default()
			.wait_semaphores(&signal_semaphores)
			.swapchains(&swapchains)
			.image_indices(&image_indices);
		let present_wait = crate::profile_wait!("present");
		let result = unsafe { self.context.swapchain_loader.queue_present(self.context.queue, &present) };
		drop(present_wait);
		match result {
			Ok(false) => {}
			Ok(true) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
				let extent = self.swapchain.extent;
				self.resize(extent.width, extent.height);
			}
			Err(error) => panic!("present failed: {error:?}"),
		}

		self.frame_slot = (slot + 1) % FRAMES_IN_FLIGHT;
		self.frame_counter += 1;
		feedback
	}

	fn collect_feedback(&mut self, slot: usize) -> Feedback {
		let readback = &self.readbacks[slot];
		if !readback.valid {
			return Feedback::default();
		}
		let counters = readback.counters();
		self.simulation.observe(counters);
		let luminance = f32::from_bits(counters[8]);
		Feedback {
			removed_volume: counters[0] as f32 * FIXED_POINT_SCALE,
			removed_soil: counters[2] as f32 * FIXED_POINT_SCALE,
			deposited_volume: counters[1] as f32 * FIXED_POINT_SCALE,
			average_log_luminance: luminance.is_finite().then_some(luminance),
			window: Some(WindowUpdate {
				origin: readback.window_origin,
				terrain: readback.terrain().to_vec(),
				water: readback.water().to_vec(),
			}),
			acoustics: None, // ---- Audio ---- filled by `render`
			probe_answers: None, // ---- Body probes ---- filled by `render`
			litter_pick: None, // ---- Ground cover ---- filled by `render`
			broken_plants: Vec::new(), // ---- Vegetation ---- filled by `render`
		}
	}

	fn upload_globals(&mut self, slot: usize, input: &FrameInput) {
		let _scope = crate::profile!("globals_upload");
		let view = super::taa::swayed_view(input.view, self.frame_counter); // ---- A5 ----
		let gi_near = self.global_illumination.begin_frame(input.camera_position, input.global_illumination);
		let globals = Globals::new(&GlobalsInput {
			view,
			proj: input.proj,
			prev_view_proj: self.previous_view_proj,
			camera_position: input.camera_position,
			time: input.time,
			sun_direction: input.sun_direction,
			environment: input.environment,
			screen_size: (self.targets.width, self.targets.height),
			domain_size: self.domain_size,
			resolution: self.resolution,
			dt: input.dt,
			underwater: input.underwater,
			exposure: input.exposure,
			frame_index: self.frame_counter,
			ocean_lengths: self.ocean_settings.cascade_lengths,
			ocean_time_scale: self.ocean_settings.time_scale,
			debug_mode: input.debug_mode,
			global_illumination: input.global_illumination,
			glossy_rays: input.glossy_rays,
			screen_ao_radius: self.screen_ao.radius(input.screen_ao),
			gi_near,
			rock: input.rock,
			surface_height_at_camera: input.surface_height,
			// ---- A5 ----
			jitter_ndc: self.taa.jitter_ndc(self.frame_counter, self.targets.width, self.targets.height),
			sand_detail: self.simulation.relief_globals(),
			sim_grid: self.simulation.grid_globals(),
		});
		self.globals_buffer.write(slot * GLOBALS_STRIDE as usize, bytemuck::bytes_of(&globals));
		self.previous_view_proj = input.proj * view;
	}

	fn record(&mut self, slot: usize, image_index: usize, input: &FrameInput, gui: Option<&imgui::DrawData>) {
		let _scope = crate::profile!("command_recording");
		let context = &self.context;
		let command_buffer = self.frames[slot].command_buffer;
		unsafe {
			context
				.device
				.reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())
				.unwrap();
			let begin = vk::CommandBufferBeginInfo::default()
				.flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
			context.device.begin_command_buffer(command_buffer, &begin).unwrap();
		}
		self.profiler.begin_frame(context, command_buffer, slot);
		unsafe {
			// Reset the per-frame counters; slot 8 (luminance) is overwritten by its own pass.
			context.device.cmd_fill_buffer(command_buffer, self.sim_resources.counters.buffer, 0, 32, 0);
		}
		memory_barrier(context, command_buffer);

		let dispatcher = Dispatcher {
			context,
			descriptors: &self.descriptors,
			command_buffer,
			globals_offset: (slot as u64 * GLOBALS_STRIDE) as u32,
		};
		let dt = simulation_dt(input);
		// ---- Ground cover ---- before the sand grid, which reads whether soil is on.
		let clock = super::litter::GroundClock { dt, time: input.time, frame: self.frame_counter };
		self.litter.record_params(&dispatcher, &input.ground, &clock);
		dispatcher.gpu_mark("setup");

		// GPU profiler: one `gpu_timed` (or `gpu_scope`) per pass; see docs/profiler.md.
		let neutral_variant = self.simulation.parity.variant();
		dispatcher.gpu_timed("ocean", || self.ocean.record(&dispatcher, neutral_variant, dt));
		dispatcher.gpu_timed("atmosphere", || self.atmosphere.record_frame(&dispatcher, neutral_variant));
		dispatcher.gpu_timed("rocks_prepare", || self.rocks.record_prepare(&dispatcher, neutral_variant, input.rock.is_some()));
		// ---- Vegetation ---- culling, bend field and the sun shadow map, before anything is lit
		let frame_counter = self.frame_counter;
		dispatcher.gpu_timed("flora_prepare", || self.flora.record_prepare(&dispatcher, neutral_variant, input, frame_counter, slot));
		let sand_scene = SandScene {
			resources: &self.sim_resources.sand,
			relief: &self.sim_resources.relief,
			launches: &input.sand_launches,
		};
		let params = &self.sim_resources.params;
		let tiles = &self.sim_resources.sand_tiles;
		dispatcher.gpu_timed("simulation", || {
			self.simulation.record(&dispatcher, dt, &input.tool, &sand_scene, params, tiles, &mut |label| {
				super::gpu_profiler::mark(context, command_buffer, label)
			})
		});
		let variant = self.simulation.parity.variant();
		// ---- Audio ---- acoustic descriptor of the finished water state
		let acoustic_input = super::acoustics::AcousticInput {
			listener: input.camera_position,
			rock: input.rock,
			frame_index: self.frame_counter,
		};
		let (resolution, domain_size) = (self.resolution, self.domain_size);
		dispatcher.gpu_timed("audio", || self.acoustics.record(&dispatcher, variant, slot, resolution, domain_size, &acoustic_input));
		// ---- /Audio ----
		// ---- Body probes ---- sand and water around the bodies, read back two frames later
		dispatcher.gpu_timed("probes", || self.probes.record(&dispatcher, variant, slot, &input.probe_questions));
		dispatcher.gpu_timed("rocks_wetness", || self.rocks.record_wetness(&dispatcher, variant, dt));
		if input.global_illumination {
			dispatcher.gpu_timed("gi", || self.global_illumination.record(&dispatcher, variant));
		}
		// ---- Ground cover ---- litter washed by the swash, culled into indirect draws, picked.
		dispatcher.gpu_timed("litter", || self.litter.record_prepare(&dispatcher, variant, slot));

		let particle_control = self.sim_resources.sand.particle_control.buffer;
		let show_rock = input.rock.is_some();
		let terrain = super::scene::TerrainView {
			camera: glam::Vec2::new(input.camera_position.x, input.camera_position.z),
			cell: self.domain_size / self.resolution as f32,
			domain: self.domain_size,
		};
		dispatcher.gpu_timed("opaque", || self.scene.record_opaque(&dispatcher, &self.targets, variant, &terrain, show_rock, particle_control));
		dispatcher.gpu_timed("litter_draw", || self.litter.record_draw(&dispatcher, &self.targets, variant)); // ---- Ground cover ----
		dispatcher.gpu_timed("flora_draw", || self.flora.record_draw(&dispatcher, &self.targets, variant, &input.flora)); // ---- Vegetation ----
		dispatcher.gpu_timed("depth_copy", || self.copy_depth_for_water(command_buffer));
		if self.screen_ao.radius(input.screen_ao) > 0.0 {
			dispatcher.gpu_timed("screen_ao", || self.screen_ao.record(&dispatcher, variant, &self.targets));
		}
		dispatcher.gpu_timed("color_copy", || self.copy_color_for_water(command_buffer));
		dispatcher.gpu_timed("water", || self.scene.record_water(&dispatcher, &self.targets, variant));
		dispatcher.gpu_timed("post_copy", || self.copy_color_for_post(command_buffer));
		// ---- A5 ---- temporal resolve in HDR, before bloom / tone mapping
		dispatcher.gpu_timed("taa", || self.taa.record(&dispatcher, variant, &self.targets));

		let post_settings = PostSettings {
			bloom_intensity: input.environment.bloom,
			tonemapper: 0.0,
			vignette: input.environment.vignette,
			hud_dim: input.hud_dim,
			show_hud: input.show_hud,
		};
		let (width, height) = (self.targets.width, self.targets.height);
		dispatcher.gpu_timed("post", || self.post.record(&dispatcher, variant, width, height, &post_settings));

		if let (Some(backend),Some(data)) = (&mut self.overlay,gui) {
			let target = &self.targets.post_a;
			dispatcher.gpu_timed("ui", || super::overlay::draw(context, command_buffer, target, backend, data));
		}
		dispatcher.gpu_timed("present_blit", || self.present_blit(command_buffer, image_index));

		let origin = self.window_origin_for(input);
		dispatcher.gpu_timed("readback", || {
			self.simulation.record_window(&dispatcher, origin);
			let sim = &self.sim_resources;
			record_copies(
				context,
				command_buffer,
				&mut self.readbacks[slot],
				&sim.counters,
				sim.images.rgba32(crate::sim::images::slot::RGBA32_WINDOW_SAND),
				sim.images.rgba32(crate::sim::images::slot::RGBA32_WINDOW_WATER),
				origin,
			);
		});
		self.profiler.end_frame(context, command_buffer, slot);
		unsafe { context.device.end_command_buffer(command_buffer).unwrap() };
	}

	fn window_origin_for(&self, input: &FrameInput) -> (usize, usize) {
		let scale = self.resolution as f32 / self.domain_size;
		let center = input.window_center * scale + glam::Vec2::splat(self.resolution as f32 * 0.5);
		let max_origin = (self.resolution as usize - WINDOW_SIZE) as f32;
		let origin = (center - glam::Vec2::splat(WINDOW_SIZE as f32 * 0.5))
			.clamp(glam::Vec2::ZERO, glam::Vec2::splat(max_origin));
		(origin.x as usize, origin.y as usize)
	}

	/// Copies the opaque depth for screen-space ambient occlusion and water refraction.
	fn copy_depth_for_water(&self, command_buffer: vk::CommandBuffer) {
		use vk::ImageLayout as Layout;
		let context = &self.context;
		let targets = &self.targets;
		transition_image(context, command_buffer, &targets.depth, Layout::DEPTH_ATTACHMENT_OPTIMAL, Layout::TRANSFER_SRC_OPTIMAL);
		transition_image(
			context,
			command_buffer,
			&targets.scene_depth,
			Layout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
			Layout::TRANSFER_DST_OPTIMAL,
		);
		copy_full_image(
			context,
			command_buffer,
			&targets.depth,
			Layout::TRANSFER_SRC_OPTIMAL,
			&targets.scene_depth,
			Layout::TRANSFER_DST_OPTIMAL,
		);
		transition_image(context, command_buffer, &targets.depth, Layout::TRANSFER_SRC_OPTIMAL, Layout::DEPTH_ATTACHMENT_OPTIMAL);
		transition_image(
			context,
			command_buffer,
			&targets.scene_depth,
			Layout::TRANSFER_DST_OPTIMAL,
			Layout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
		);
	}

	/// Copies the opaque colour so the water pass can sample the scene behind it.
	fn copy_color_for_water(&self, command_buffer: vk::CommandBuffer) {
		use vk::ImageLayout as Layout;
		let context = &self.context;
		let targets = &self.targets;
		transition_image(context, command_buffer, &targets.hdr, Layout::COLOR_ATTACHMENT_OPTIMAL, Layout::TRANSFER_SRC_OPTIMAL);
		copy_full_image(
			context,
			command_buffer,
			&targets.hdr,
			Layout::TRANSFER_SRC_OPTIMAL,
			&targets.scene_color,
			Layout::GENERAL,
		);
		transition_image(context, command_buffer, &targets.hdr, Layout::TRANSFER_SRC_OPTIMAL, Layout::COLOR_ATTACHMENT_OPTIMAL);
	}

	/// Copies the finished HDR image into the sampled scene colour used by post-processing.
	fn copy_color_for_post(&self, command_buffer: vk::CommandBuffer) {
		let context = &self.context;
		let targets = &self.targets;
		transition_image(
			context,
			command_buffer,
			&targets.hdr,
			vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
			vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
		);
		copy_full_image(
			context,
			command_buffer,
			&targets.hdr,
			vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
			&targets.scene_color,
			vk::ImageLayout::GENERAL,
		);
		transition_image(
			context,
			command_buffer,
			&targets.hdr,
			vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
			vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
		);
		memory_barrier(context, command_buffer);
	}

	/// Blits the tone-mapped image to the swapchain and prepares it for presentation.
	fn present_blit(&self, command_buffer: vk::CommandBuffer, image_index: usize) {
		let context = &self.context;
		let swapchain_image = self.swapchain.images[image_index];
		let color_range = vk::ImageSubresourceRange {
			aspect_mask: vk::ImageAspectFlags::COLOR,
			base_mip_level: 0,
			level_count: 1,
			base_array_layer: 0,
			layer_count: 1,
		};
		transition_raw(
			context,
			command_buffer,
			swapchain_image,
			color_range,
			vk::ImageLayout::UNDEFINED,
			vk::ImageLayout::TRANSFER_DST_OPTIMAL,
		);
		let source = &self.targets.post_a;
		let extent = self.swapchain.extent;
		let layers = vk::ImageSubresourceLayers {
			aspect_mask: vk::ImageAspectFlags::COLOR,
			mip_level: 0,
			base_array_layer: 0,
			layer_count: 1,
		};
		let blit = vk::ImageBlit::default()
			.src_subresource(layers)
			.src_offsets([
				vk::Offset3D::default(),
				vk::Offset3D { x: source.width as i32, y: source.height as i32, z: 1 },
			])
			.dst_subresource(layers)
			.dst_offsets([
				vk::Offset3D::default(),
				vk::Offset3D { x: extent.width as i32, y: extent.height as i32, z: 1 },
			]);
		unsafe {
			context.device.cmd_blit_image(
				command_buffer,
				source.image,
				vk::ImageLayout::GENERAL,
				swapchain_image,
				vk::ImageLayout::TRANSFER_DST_OPTIMAL,
				&[blit],
				vk::Filter::NEAREST,
			);
		}
		transition_raw(
			context,
			command_buffer,
			swapchain_image,
			color_range,
			vk::ImageLayout::TRANSFER_DST_OPTIMAL,
			vk::ImageLayout::PRESENT_SRC_KHR,
		);
	}
}

/// Seconds the simulation advances this frame.
fn simulation_dt(input: &FrameInput) -> f32 {
	input.dt.clamp(1.0 / 240.0, 1.0 / 20.0)
}

fn copy_full_image(
	context: &crate::vulkan::VulkanContext,
	command_buffer: vk::CommandBuffer,
	source: &crate::vulkan::Image,
	source_layout: vk::ImageLayout,
	target: &crate::vulkan::Image,
	target_layout: vk::ImageLayout,
) {
	let layers = vk::ImageSubresourceLayers {
		aspect_mask: source.aspect,
		mip_level: 0,
		base_array_layer: 0,
		layer_count: 1,
	};
	let region = vk::ImageCopy::default()
		.src_subresource(layers)
		.dst_subresource(layers)
		.extent(vk::Extent3D { width: source.width, height: source.height, depth: 1 });
	unsafe {
		context.device.cmd_copy_image(
			command_buffer,
			source.image,
			source_layout,
			target.image,
			target_layout,
			&[region],
		);
	}
}

#[allow(dead_code)]
fn _assert_swapchain_used(_: &Swapchain) {}
