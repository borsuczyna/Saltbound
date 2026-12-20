//! Frame orchestration: owns every GPU resource and records one frame at a time.

mod acoustics; // ---- Audio ----
mod atmosphere;
mod bindings;
mod clump_draw;
mod frame;
pub mod flora; // ---- Vegetation ----
mod global_illumination;
pub mod frame_sync;
pub mod globals;
mod gpu_profiler;
pub mod litter; // ---- Ground cover ----
mod ocean;
mod overlay;
mod particle_draw;
mod post;
mod readback;
pub mod rocks;
mod scene;
mod screen_ao;
mod screenshot;
mod taa; // ---- A5 ----
mod targets;
mod clipmap_indices;
mod terrain_clipmap;

use ash::vk;
use glam::{Mat4, Vec2, Vec3};
use winit::window::Window;

use crate::config::{GiSettings, OceanSettings, SimSettings};
use crate::sim::dispatch::Dispatcher;
use crate::sim::images::GridSizes;
use crate::sim::tools::ToolCommand;
use crate::sim::{SimResources, Simulation};
use crate::vulkan::buffer::Buffer;
use crate::vulkan::commands::{create_command_pool, submit_once};
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::swapchain::Swapchain;
use crate::vulkan::VulkanContext;

use acoustics::AcousticAnalysis; // ---- Audio ----
pub use acoustics::AcousticReadback; // ---- Audio ----
use atmosphere::AtmosphereResources;
use global_illumination::GlobalIllumination;
use screen_ao::ScreenAo;
use frame_sync::{FrameSync, FRAMES_IN_FLIGHT};
use globals::{Globals, GlobalsInput, GLOBALS_STRIDE};
use gpu_profiler::GpuProfiler;
use ocean::OceanResources;
use post::PostPipelines;
pub use readback::WINDOW_SIZE;
use readback::ReadbackSlot;
use scene::ScenePipelines;
use taa::Taa; // ---- A5 ----
use targets::RenderTargets;

/// Everything the application hands to the renderer for one frame.
pub struct FrameInput {
	pub view: Mat4,
	pub proj: Mat4,
	pub camera_position: Vec3,
	pub time: f32,
	pub dt: f32,
	pub sun_direction: Vec3,
	pub environment: crate::environment::Environment,
	pub underwater: bool,
	pub exposure: f32,
	pub debug_mode: u32,
	pub global_illumination: bool,
	pub glossy_rays: bool,
	pub screen_ao: bool,
	pub rock: Option<Vec3>,
	pub tool: ToolCommand,
	pub hud_dim: bool,
	pub show_hud: bool,
	/// World XZ position the CPU terrain mirror window should be centred on.
	pub window_center: Vec2,
	/// The visitor's feet: prints in the sand, and where the fine relief lies.
	pub footing: crate::sim::sand::footsteps::Footing,
	pub surface_height: f32,
	/// Sand set flying this frame: the debug pour and the sand thrown out of craters.
	pub sand_launches: Vec<crate::sim::sand::pour::SandPour>,
	/// Heaps laid down and hollows taken out of the sand (craters).
	pub sand_mounds: Vec<crate::sim::sand_grid::tools::SandMound>,
	/// Body physics: questions about sand and water for the GPU probes.
	pub probe_questions: crate::physics::probe_port::ProbeQuestions,
	/// Ground cover: settings, the litter pick, loose pieces and taken items.
	pub ground: crate::world::ground_cover::GroundFrame,
	/// Vegetation: draw distances, shadows, wind (src/renderer/flora).
	pub flora: crate::config::FloraSettings,
}

/// Window of terrain / water cells read back from the GPU.
pub struct WindowUpdate {
	pub origin: (usize, usize),
	pub terrain: Vec<[f32; 4]>,
	pub water: Vec<[f32; 4]>,
}

/// Data returned from frames that finished on the GPU a couple of frames ago.
#[derive(Default)]
pub struct Feedback {
	pub removed_volume: f32,
	/// Soil in the removed sand (m³), see `crate::sim::inventory`.
	pub removed_soil: f32,
	pub deposited_volume: f32,
	pub average_log_luminance: Option<f32>,
	pub window: Option<WindowUpdate>,
	// ---- Audio ----
	/// Acoustic descriptor of a finished frame (see src/audio).
	pub acoustics: Option<AcousticReadback>,
	/// Body physics: answers of the GPU probes of a finished frame.
	pub probe_answers: Option<crate::physics::probe_port::ProbeAnswers>,
	/// Ground cover: the litter under the reticle, from a finished frame.
	pub litter_pick: Option<crate::world::ground_cover::pick::PickAnswer>,
	/// Vegetation: shrubs and tussocks dug out near the camera that fell apart, from a finished frame.
	pub broken_plants: Vec<crate::world::flora::broken::BrokenPlant>,
}

pub struct Renderer {
	overlay: Option<imgui_rs_vulkan_renderer::Renderer>,
	pub resolution: u32,
	pub domain_size: f32,
	pub simulation: Simulation,
	ocean_settings: OceanSettings,
	frame_counter: u32,
	frame_slot: usize,
	previous_view_proj: Mat4,
	lighting_mode: (bool, bool),
	window_cells: (usize, usize),
	sim_resources: SimResources,
	ocean: OceanResources,
	atmosphere: AtmosphereResources,
	global_illumination: GlobalIllumination,
	screen_ao: ScreenAo,
	rocks: rocks::RockRenderer,
	flora: flora::FloraRenderer, // ---- Vegetation ----
	targets: RenderTargets,
	scene: ScenePipelines,
	post: PostPipelines,
	taa: Taa, // ---- A5 ----
	acoustics: AcousticAnalysis, // ---- Audio ----
	probes: crate::physics::probe_gpu::GpuProbes, // ---- Body probes ----
	litter: litter::LitterRenderer, // ---- Ground cover ----
	profiler: GpuProfiler,
	globals_buffer: Buffer,
	frames: Vec<FrameSync>,
	readbacks: Vec<ReadbackSlot>,
	render_finished: Vec<vk::Semaphore>,
	swapchain: Swapchain,
	descriptors: GlobalDescriptors,
	pool: vk::CommandPool,
	// Declared last so it is dropped last.
	context: VulkanContext,
}

impl Renderer {
	pub fn new(
		window: &Window,
		validation: bool,
		resolution: u32,
		water_resolution: u32,
		domain_size: f32,
		terrain: &[[f32; 4]],
		seed: u32,
		gi_settings: GiSettings,
	) -> Self {
		let context = VulkanContext::new(window, validation);
		let pool = create_command_pool(&context);
		let descriptors = GlobalDescriptors::new(&context);
		let size = window.inner_size();
		let swapchain = Swapchain::new(&context, size.width, size.height, vk::SwapchainKHR::null());
		let targets = RenderTargets::new(&context, pool, size.width, size.height);

		let atmosphere = AtmosphereResources::new(&context, pool, &descriptors);
		let global_illumination = GlobalIllumination::new(&context, pool, &descriptors, gi_settings);
		let screen_ao = ScreenAo::new(&context, descriptors.pipeline_layout, gi_settings.screen_ao);
		let ocean = OceanResources::new(&context, pool, &descriptors, OceanSettings::default(), seed);
		let sizes = GridSizes::new(water_resolution, resolution, domain_size);
		let sim_resources = SimResources::new(&context, pool, sizes, domain_size, terrain);
		let simulation = Simulation::new(&context, &descriptors, SimSettings::default(), sizes, domain_size);
		let rocks = rocks::RockRenderer::new(&context, pool, &descriptors, water_resolution);
		let flora = flora::FloraRenderer::new(&context, pool, descriptors.pipeline_layout); // ---- Vegetation ----
		let scene = ScenePipelines::new(&context, pool, &descriptors);
		let post = PostPipelines::new(&context, &descriptors);
		let taa = Taa::new(&context, descriptors.pipeline_layout); // ---- A5 ----
		let acoustics = AcousticAnalysis::new(&context, descriptors.pipeline_layout); // ---- Audio ----
		let probes = crate::physics::probe_gpu::GpuProbes::new(&context, descriptors.pipeline_layout); // ---- Body probes ----
		// ---- Ground cover ----
		let litter = litter::LitterRenderer::new(
			&context,
			pool,
			descriptors.pipeline_layout,
			sizes.sand,
			crate::world::ground_cover::ground_map::GROUND_MAP_TEXELS as u32,
		);
		let profiler = GpuProfiler::new(&context);

		let globals_buffer = Buffer::host(
			&context,
			GLOBALS_STRIDE * FRAMES_IN_FLIGHT as u64,
			vk::BufferUsageFlags::UNIFORM_BUFFER,
		);
		let frames = (0..FRAMES_IN_FLIGHT).map(|_| FrameSync::new(&context, pool)).collect();
		let readbacks = (0..FRAMES_IN_FLIGHT).map(|_| ReadbackSlot::new(&context)).collect();
		let render_finished = Self::create_semaphores(&context, swapchain.images.len());

		let renderer = Self {
			overlay: None,
			resolution,
			domain_size,
			simulation,
			ocean_settings: ocean.settings,
			frame_counter: 0,
			frame_slot: 0,
			previous_view_proj: Mat4::IDENTITY,
			lighting_mode: (false, false),
			window_cells: (0, 0),
			sim_resources,
			ocean,
			atmosphere,
			global_illumination,
			screen_ao,
			rocks,
			flora,
			targets,
			scene,
			post,
			taa,
			acoustics,
			probes,
			litter,
			profiler,
			globals_buffer,
			frames,
			readbacks,
			render_finished,
			swapchain,
			descriptors,
			pool,
			context,
		};
		renderer.write_descriptors();
		renderer.bake_atmosphere();
		renderer
	}

	fn create_semaphores(context: &VulkanContext, count: usize) -> Vec<vk::Semaphore> {
		(0..count)
			.map(|_| unsafe {
				context.device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).unwrap()
			})
			.collect()
	}

	fn write_descriptors(&self) {
		let sources = bindings::sources(
			&self.globals_buffer,
			&self.atmosphere,
			&self.global_illumination,
			&self.ocean,
			&self.sim_resources,
			&self.targets,
			&self.acoustics.bins,
			&self.rocks.resources,
			(&self.probes.questions, &self.probes.answers),
			&self.litter.resources,
			&self.flora.resources,
		);
		self.descriptors.write(&self.context, &sources);
	}

	/// Computes the static atmosphere LUTs once.
	fn bake_atmosphere(&self) {
		let globals = Globals::new(&GlobalsInput {
			view: Mat4::IDENTITY,
			proj: Mat4::IDENTITY,
			prev_view_proj: Mat4::IDENTITY,
			camera_position: Vec3::new(0.0, 1.75, 0.0),
			time: 0.0,
			sun_direction: Vec3::new(0.0, 0.2, -1.0).normalize(),
			screen_size: (self.targets.width, self.targets.height),
			domain_size: self.domain_size,
			resolution: self.resolution,
			dt: 0.016,
			underwater: false,
			exposure: 1.0,
			frame_index: 0,
			ocean_lengths: self.ocean_settings.cascade_lengths,
			ocean_time_scale: 1.0,
			debug_mode: 0,
			environment: crate::environment::Environment::new(10.0,Vec2::X),
			global_illumination: false,
			glossy_rays: false,
			screen_ao_radius: 0.0,
			gi_near: [0.0, 0.0, 1.0, 0.0],
			rock: None,
			surface_height_at_camera: 0.0,
			jitter_ndc: [0.0, 0.0], // ---- A5 ----
			sand_detail: [0.0; 4],
			sim_grid: self.simulation.grid_globals(),
		});
		self.globals_buffer.write(0, bytemuck::bytes_of(&globals));
		submit_once(&self.context, self.pool, |command_buffer| {
			let dispatcher = Dispatcher {
				context: &self.context,
				descriptors: &self.descriptors,
				command_buffer,
				globals_offset: 0,
			};
			self.atmosphere.record_bake(&dispatcher, self.simulation.parity.variant());
		});
	}

	/// Recreates window-size resources after a resize.
	pub fn resize(&mut self, width: u32, height: u32) {
		unsafe { self.context.device.device_wait_idle().unwrap() };
		let old = self.swapchain.handle;
		let new_swapchain = Swapchain::new(&self.context, width, height, old);
		self.swapchain.destroy(&self.context);
		self.swapchain = new_swapchain;
		for &semaphore in &self.render_finished {
			unsafe { self.context.device.destroy_semaphore(semaphore, None) };
		}
		self.render_finished = Self::create_semaphores(&self.context, self.swapchain.images.len());
		self.targets.destroy(&self.context);
		self.targets = RenderTargets::new(&self.context, self.pool, width, height);
		self.taa.invalidate_history(); // ---- A5 ----
		self.write_descriptors();
	}

	/// Replaces the rock field (uploaded with the next frame).
	pub fn set_rocks(&mut self, instances: &[crate::world::rocks::RockInstance]) {
		self.rocks.set_instances(instances);
		self.flora.invalidate_rocks();
		self.simulation.observe_rocks(instances);
	}

	/// New poses of moved rocks (held, thrown, settled), uploaded with the next frame. The rock
	/// layer of the sun shadow map is redrawn only where a rock moved.
	pub fn update_rocks(&mut self, upload: &crate::world::rocks::interaction::RockUpload) {
		let changes = self.rocks.update_poses(&upload.instances, upload.refresh_static);
		if changes.replaced {
			self.flora.invalidate_rocks();
		} else {
			self.flora.rocks_moved(&changes.moved);
		}
		self.simulation.observe_rocks(&upload.instances);
	}

	// ---- Ground cover ----
	/// The ground map of a new island: soil and litter. Call before the first frame of the island
	/// (the sand grid reads the soil when it starts).
	pub fn set_ground(&mut self, map: &crate::world::ground_cover::ground_map::GroundMap) {
		debug_assert!((map.domain - self.domain_size).abs() < 1e-3, "ground map and simulation differ in size");
		unsafe { self.context.device.device_wait_idle().unwrap() };
		self.litter.set_ground(&self.context, self.pool, map);
	}

	// ---- Root plates ----
	/// The hold of the roots of a new planting on the sand (no digging under the trees).
	pub fn set_root_map(&mut self, roots: &crate::sim::sand_grid::roots::RootMap) {
		unsafe { self.context.device.device_wait_idle().unwrap() };
		self.sim_resources.set_root_map(&self.context, self.pool, roots);
	}

	pub fn device_name(&self) -> String {
		self.context
			.device_properties
			.device_name_as_c_str()
			.map(|name| name.to_string_lossy().into_owned())
			.unwrap_or_default()
	}
}

impl Drop for Renderer {
	fn drop(&mut self) {
		unsafe { self.context.device.device_wait_idle().ok() };
		drop(self.overlay.take());
		let context = &self.context;
		for frame in &self.frames {
			frame.destroy(context);
		}
		for slot in &self.readbacks {
			slot.destroy(context);
		}
		for &semaphore in &self.render_finished {
			unsafe { context.device.destroy_semaphore(semaphore, None) };
		}
		self.globals_buffer.destroy(context);
		self.scene.destroy(context);
		self.post.destroy(context);
		self.taa.destroy(context); // ---- A5 ----
		self.acoustics.destroy(context); // ---- Audio ----
		self.probes.destroy(context); // ---- Body probes ----
		self.litter.destroy(context); // ---- Ground cover ----
		self.profiler.destroy(context);
		self.simulation.destroy(context);
		self.sim_resources.destroy(context);
		self.ocean.destroy(context);
		self.atmosphere.destroy(context);
		self.global_illumination.destroy(context);
		self.screen_ao.destroy(context);
		self.rocks.destroy(context);
		self.flora.destroy(context); // ---- Vegetation ----
		self.targets.destroy(context);
		self.swapchain.destroy(context);
		self.descriptors.destroy(context);
		unsafe { context.device.destroy_command_pool(self.pool, None) };
	}
}
