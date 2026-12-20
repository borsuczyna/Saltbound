//! Quality presets and tunable simulation parameters.

/// Graphics / simulation quality preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
	Low,
	Medium,
	High,
	Ultra,
}

impl Quality {
	/// Simulation grid resolution (cells per side).
	pub fn sim_resolution(self) -> u32 {
		match self {
			Quality::Low => 512,
			Quality::Medium => 1024,
			Quality::High => 1024,
			Quality::Ultra => 1536,
		}
	}

	/// Heightfield global illumination and screen-space ambient occlusion budget.
	pub fn global_illumination(self) -> GiSettings {
		match self {
			Quality::Low => GiSettings {
				resolution: 128,
				near_extent: 24.0,
				slices: 3,
				steps: 8,
				history_frames: 8.0,
				near_radius: 6.0,
				far_radius: 30.0,
				screen_ao: None,
			},
			Quality::Medium => GiSettings {
				resolution: 160,
				near_extent: 28.0,
				slices: 4,
				steps: 9,
				history_frames: 7.0,
				near_radius: 7.0,
				far_radius: 35.0,
				screen_ao: Some(ScreenAoSettings { slices: 1, steps: 4, radius: 0.3 }),
			},
			Quality::High => GiSettings {
				resolution: 192,
				near_extent: 32.0,
				slices: 4,
				steps: 10,
				history_frames: 6.0,
				near_radius: 8.0,
				far_radius: 40.0,
				screen_ao: Some(ScreenAoSettings { slices: 2, steps: 4, radius: 0.35 }),
			},
			Quality::Ultra => GiSettings {
				resolution: 256,
				near_extent: 32.0,
				slices: 6,
				steps: 12,
				history_frames: 6.0,
				near_radius: 9.0,
				far_radius: 40.0,
				screen_ao: Some(ScreenAoSettings { slices: 2, steps: 6, radius: 0.4 }),
			},
		}
	}

	pub fn from_name(name: &str) -> Option<Self> {
		match name.to_lowercase().as_str() {
			"low" => Some(Quality::Low),
			"medium" => Some(Quality::Medium),
			"high" => Some(Quality::High),
			"ultra" => Some(Quality::Ultra),
			_ => None,
		}
	}
}

/// Heightfield global illumination: a two-level world-space clipmap of sky visibility, bent
/// normal and terrain bounce (see shaders/lighting/gi_common.glsl).
#[derive(Clone, Copy, Debug)]
pub struct GiSettings {
	/// Texels per side of both clipmap levels (multiple of 8).
	pub resolution: u32,
	/// Side length in metres of the camera-centred near level; the far level spans the domain.
	pub near_extent: f32,
	/// Vertical slices gathered per texel and frame (each slice marches both ways).
	pub slices: u32,
	/// Height samples per slice side, geometrically spaced out to the march radius.
	pub steps: u32,
	/// Effective number of frames blended by the exponential history (rotated slices).
	pub history_frames: f32,
	/// March radius in metres of near and far texels.
	pub near_radius: f32,
	pub far_radius: f32,
	pub screen_ao: Option<ScreenAoSettings>,
}

/// Screen-space ambient occlusion for detail below the clipmap resolution.
#[derive(Clone, Copy, Debug)]
pub struct ScreenAoSettings {
	pub slices: u32,
	pub steps: u32,
	/// World-space radius in metres.
	pub radius: f32,
}

/// Physical parameters of the sand and water solvers.
#[derive(Clone, Copy)]
pub struct SimSettings {
	pub avalanche_iterations: u32,
	pub avalanche_rate: f32,
	pub moisture_diffusion: f32,
	pub disturbance_gain: f32,
	pub manning_roughness: f32,
	pub water_viscosity: f32,
	pub water_drag: f32,
	pub water_roughness_damping: f32,
	pub boundary_strength: f32,
	pub max_substep: f32,
	pub max_substeps: u32,
	pub erode_rate: f32,
	pub deposit_rate: f32,
	pub capacity_factor: f32,
	pub infiltration_rate: f32,
	pub groundwater_drain: f32,
	pub wet_rate: f32,
	pub evaporation_rate: f32,
	pub foam_gain: f32,
	pub foam_decay: f32,
	/// Fading rate (1/s) of the milky aerated veil once the breaking stops.
	pub veil_decay: f32,
	pub dig_speed: f32,
	pub deposit_speed: f32,
	pub advection_strength: f32,
	pub swell_amplitude: f32,
	pub swell_period: f32,
	/// Crest height (m) and duration (s) of the wave sent by the panel's "Send big wave".
	pub big_wave_height: f32,
	pub big_wave_period: f32,
	pub seep_rate: f32,
	pub water_table_level: f32,
	pub moisture_drain_down: f32,
}

impl Default for SimSettings {
	fn default() -> Self {
		Self {
			avalanche_iterations: 4,
			avalanche_rate: 0.12,
			moisture_diffusion: 0.01,
			disturbance_gain: 40.0,
			manning_roughness: 0.025,
			water_viscosity: 0.0,
			water_drag: 0.035,
			water_roughness_damping: 180.0,
			boundary_strength: 3.0,
			max_substep: 0.006,
			max_substeps: 6,
			erode_rate: 0.2,
			deposit_rate: 2.0,
			capacity_factor: 0.006,
			infiltration_rate: 0.002,
			groundwater_drain: 0.00003,
			wet_rate: 2.0,
			evaporation_rate: 0.025,
			foam_gain: 1.2,
			foam_decay: 0.5,
			veil_decay: 1.5,
			dig_speed: 1.6,
			deposit_speed: 0.012,
			advection_strength: 1.0,
			swell_amplitude: 0.24,
			swell_period: 6.2,
			big_wave_height: 1.4,
			big_wave_period: 9.0,
			seep_rate: 0.08,
			water_table_level: 0.0,
			moisture_drain_down: 0.12,
		}
	}
}

/// Direction (radians from +X towards +Z) the main swell travels in: straight onto the spawn beach.
/// Matches `SWELL_MAIN_DIRECTION` in `shaders/sim/water_swell.glsl`.
pub fn swell_travel_direction() -> f32 {
	let travel = -crate::world::coast::SPAWN_DIRECTION;
	travel.y.atan2(travel.x)
}

/// Ocean spectrum parameters.
#[derive(Clone, Copy)]
pub struct OceanSettings {
	pub cascade_lengths: [f32; 3],
	pub wind_speed: f32,
	/// Direction the wind waves travel in (radians from +X towards +Z).
	pub wind_direction: f32,
	pub fetch: f32,
	pub choppiness: f32,
	pub foam_gain: f32,
	pub foam_decay: f32,
	pub foam_bias: f32,
	pub time_scale: f32,
}

impl Default for OceanSettings {
	fn default() -> Self {
		Self {
			cascade_lengths: [400.0, 80.0, 16.0],
			wind_speed: 3.6,
			// Light wind from the open sea, aligned with the swell: the chop stays long-crested.
			wind_direction: swell_travel_direction(),
			fetch: 20000.0,
			choppiness: 0.3,
			foam_gain: 1.0,
			foam_decay: 0.8,
			foam_bias: 0.2,
			time_scale: 1.0,
		}
	}
}
