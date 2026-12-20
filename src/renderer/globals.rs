//! CPU mirror of the `Globals` uniform block in `shaders/bindings.glsl` (std140).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// Size of one uniform slot (aligned for dynamic offsets).
pub const GLOBALS_STRIDE: u64 = 768;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
	pub view: [[f32; 4]; 4],
	pub proj: [[f32; 4]; 4],
	pub view_proj: [[f32; 4]; 4],
	pub inv_view_proj: [[f32; 4]; 4],
	pub prev_view_proj: [[f32; 4]; 4],
	pub camera_position: [f32; 4],
	pub sun_direction: [f32; 4],
	pub sun_irradiance: [f32; 4],
	pub screen: [f32; 4],
	pub sim: [f32; 4],
	pub sea: [f32; 4],
	pub ocean_config: [f32; 4],
	pub atmosphere: [f32; 4],
	pub misc: [f32; 4],
	pub trace: [f32; 4],
	pub rock: [f32; 4],
	pub environment: [f32; 4],
	pub detail: [f32; 4],
	pub gi_near: [f32; 4],
	pub beach: [f32; 4],
	/// Water cells per side, metres per water cell, drift blend, parity mask of the simulation core.
	pub sim_grid: [f32; 4],
}

// Shared with shaders/common/bindings.glsl. Dynamic uniform slots are 768 bytes.
const _: () = assert!(std::mem::size_of::<Globals>() <= GLOBALS_STRIDE as usize);

/// Everything needed to fill the uniform block for one frame.
pub struct GlobalsInput {
	pub view: Mat4,
	pub proj: Mat4,
	pub prev_view_proj: Mat4,
	pub camera_position: Vec3,
	pub time: f32,
	pub sun_direction: Vec3,
	pub environment: crate::environment::Environment,
	pub screen_size: (u32, u32),
	pub domain_size: f32,
	pub resolution: u32,
	pub dt: f32,
	pub underwater: bool,
	pub exposure: f32,
	pub frame_index: u32,
	pub ocean_lengths: [f32; 3],
	pub ocean_time_scale: f32,
	pub debug_mode: u32,
	pub global_illumination: bool,
	pub glossy_rays: bool,
	/// Screen-space ambient occlusion radius in metres (0 = off).
	pub screen_ao_radius: f32,
	/// Near clipmap level: world XZ corner, extent (m), history parity.
	pub gi_near: [f32; 4],
	pub rock: Option<Vec3>,
	pub surface_height_at_camera: f32,
	/// ---- A5 ---- sub-pixel TAA jitter in NDC units (0 when TAA is off).
	pub jitter_ndc: [f32; 2],
	/// Fine sand relief (`G.detail`): centre x, z, size (m), texels per side.
	pub sand_detail: [f32; 4],
	/// `G.simGrid`, see `Simulation::grid_globals`.
	pub sim_grid: [f32; 4],
}

impl Globals {
	pub fn new(input: &GlobalsInput) -> Self {
		let view_proj = input.proj * input.view;
		let (width, height) = (input.screen_size.0 as f32, input.screen_size.1 as f32);
		Self {
			view: input.view.to_cols_array_2d(),
			proj: input.proj.to_cols_array_2d(),
			view_proj: view_proj.to_cols_array_2d(),
			inv_view_proj: view_proj.inverse().to_cols_array_2d(),
			prev_view_proj: input.prev_view_proj.to_cols_array_2d(),
			camera_position: [
				input.camera_position.x,
				input.camera_position.y,
				input.camera_position.z,
				input.time,
			],
			sun_direction: [input.sun_direction.x, input.sun_direction.y, input.sun_direction.z, 0.0],
			// Top-of-atmosphere illuminance scale; angular radius of the sun disc (rad).
			sun_irradiance: [input.environment.sunlight, input.environment.sunlight, input.environment.sunlight, 0.00465],
			environment: [input.environment.moonlight, input.environment.sky,
				input.environment.swell_angle.to_radians(), input.environment.cross_sea],
			screen: [width, height, 1.0 / width, 1.0 / height],
			sim: [
				input.domain_size,
				input.resolution as f32,
				input.domain_size / input.resolution as f32,
				input.dt,
			],
			sea: [0.0, input.underwater as u32 as f32, input.exposure, input.frame_index as f32],
			ocean_config: [
				input.ocean_lengths[0],
				input.ocean_lengths[1],
				input.ocean_lengths[2],
				input.ocean_time_scale,
			],
			atmosphere: [6360.0, 6460.0, 16000.0, 0.3],
			trace: [
				input.global_illumination as u32 as f32,
				input.glossy_rays as u32 as f32,
				(input.screen_ao_radius > 0.0) as u32 as f32,
				input.screen_ao_radius,
			],
			gi_near: input.gi_near,
			beach: input.environment.beach,
			rock: input.rock.map_or([0.0; 4], |p| [p.x, p.y, p.z, 1.0]),
			detail: input.sand_detail,
			sim_grid: input.sim_grid,
			misc: [
				input.debug_mode as f32,
				input.jitter_ndc[0],
				input.jitter_ndc[1],
				input.surface_height_at_camera,
			],
		}
	}
}
