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
	/// Cells per side of the main sand grid over the 160 m domain (swash grid.wgsl): 7.8 cm cells
	/// on High and Ultra. A multiple of the 16-cell tile and at most 2048 (the tile list encoding).
	pub fn sim_resolution(self) -> u32 {
		match self {
			Quality::Low => 1024,
			Quality::Medium => 1536,
			Quality::High => 2048,
			Quality::Ultra => 2048,
		}
	}

	/// Shallow-water grid resolution (cells per side of the 160 m domain): 7.8 cm cells on Ultra.
	/// The solver's time step follows the cell size (swash Water.ts).
	pub fn water_resolution(self) -> u32 {
		match self {
			Quality::Low => 768,
			Quality::Medium => 1024,
			Quality::High => 1536,
			Quality::Ultra => 2048,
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

	/// Vegetation budget: planting density, draw distances, levels of detail and the sun shadow map.
	/// The vegetation the game starts with, whatever the quality: the look the user chose
	/// (dense grove, far draw distance, full detail, grass shadows), with the shadow map size
	/// of the quality.
	pub fn preferred_flora(self) -> FloraSettings {
		let ultra = Quality::Ultra.flora();
		let own = self.flora();
		FloraSettings { shadow_resolution: own.shadow_resolution, shadow_level: own.shadow_level, ..ultra }
	}

	pub fn flora(self) -> FloraSettings {
		let (density, draw_distance, grass_distance, detail) = match self {
			Quality::Low => (0.6, 70.0, 22.0, 0.7),
			Quality::Medium => (0.8, 90.0, 28.0, 0.85),
			Quality::High => (1.0, 120.0, 36.0, 1.0),
			Quality::Ultra => (2.0, 250.0, 80.0, 2.0),
		};
		let (shadow_resolution, shadow_extent, shadow_level, grass_shadows) = match self {
			Quality::Low => (1024, 40.0, 2, false),
			Quality::Medium => (1536, 48.0, 1, false),
			Quality::High => (2048, 56.0, 1, true),
			Quality::Ultra => (2048, 64.0, 0, true),
		};
		FloraSettings {
			enabled: true,
			density,
			draw_distance,
			grass_distance,
			detail,
			shadows: true,
			grass_shadows,
			shadow_resolution,
			shadow_extent,
			shadow_level,
			wind: 1.0,
			leaflet_width: DEFAULT_LEAFLET_WIDTH,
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
	/// Sand moved by running water, 1 = swash (Meyer-Peter & Mueller bed load).
	pub sand_transport: f32,
	/// Strength of the vortex that digs around solids standing in running water.
	pub sand_scour: f32,
	/// How strongly moving grains level the bed, relative to the bed load: wears prints away.
	pub sand_levelling: f32,
	/// Seconds of running water after which single marks have returned to the original profile.
	pub sand_recovery: f32,
	/// Seconds the shine of a water film lasts on the sand after the water has gone.
	pub sand_film_time: f32,
	/// Manning roughness of the bed (s / m^(1/3)).
	pub manning_roughness: f32,
	/// Viscosity against short, jittering waves (m^2/s), on converging flow only (swash `calm`).
	pub short_wave_damping: f32,
	/// How hard the rim follows the open sea: 1 = swash's relaxation rate.
	pub boundary_strength: f32,
	/// Foam made by breaking, 1 = swash.
	pub foam_gain: f32,
	/// Seconds a thick foam patch lives.
	pub foam_life: f32,
	/// Amplitude (m) of the swell on the shelf: its significant height is twice this.
	pub swell_amplitude: f32,
	/// Peak period (s) of the groundswell.
	pub swell_period: f32,
	/// Crest height (m) and duration (s) of the wave sent by the panel's "Send big wave".
	pub big_wave_height: f32,
	pub big_wave_period: f32,
	/// Exchange of water between the surface and the sand, 1 = swash; 0 holds every drop on top.
	pub ground_exchange: f32,
}

impl Default for SimSettings {
	fn default() -> Self {
		Self {
			sand_transport: 1.0,
			sand_scour: 1.0,
			sand_levelling: 0.3,
			sand_recovery: 900.0,
			sand_film_time: 6.0,
			manning_roughness: 0.021,
			short_wave_damping: 0.01,
			boundary_strength: 1.0,
			foam_gain: 1.0,
			foam_life: 5.5,
			swell_amplitude: 0.24,
			swell_period: 7.7,
			big_wave_height: 1.4,
			big_wave_period: 9.0,
			ground_exchange: 1.0,
		}
	}
}

/// Direction (radians from +X towards +Z) the main swell travels in: straight onto the spawn beach.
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

// ---- Ground cover (soil, litter, branches) ----

/// Soil under the grove and the litter on the ground (src/world/ground_cover, src/renderer/litter).
#[derive(Clone, Copy, Debug)]
pub struct GroundSettings {
	/// Humus-rich soil under the grove: its colour and its law in the sand simulation.
	pub soil: bool,
	/// Multiplier of the litter the ground map lays out (0 = bare ground, 1 = as baked).
	pub litter_density: f32,
	/// Litter within this distance (m) is drawn as meshes; beyond it only as colour on the ground.
	pub draw_distance: f32,
	/// Running water washes light litter away and leaves it along the swash limit.
	pub wash: bool,
	/// Most picked-up litter items simulated as rigid bodies at once; older ones rest as scenery.
	pub max_bodies: usize,
	/// The photographed forest floor: 0 = the procedural soil only, 1 = the scans in full.
	pub floor_texture: f32,
	/// Multiplier of the size of one repeat of the scans on the ground (1 = as photographed).
	pub floor_tiling: f32,
	/// Parallax occlusion of the scans near the camera: leaves and clods stand out of the ground.
	pub floor_parallax: bool,
}

impl Quality {
	/// Ground cover budget: about 0.3 ms on High at 1080p (RTX 5050 Laptop).
	pub fn ground_cover(self) -> GroundSettings {
		let (litter_density, draw_distance) = match self {
			Quality::Low => (0.6, 8.0),
			Quality::Medium => (0.85, 10.0),
			Quality::High => (1.0, 12.0),
			Quality::Ultra => (1.0, 15.0),
		};
		GroundSettings {
			soil: true,
			litter_density,
			draw_distance,
			wash: true,
			max_bodies: 24,
			floor_texture: 1.0,
			floor_tiling: 1.0,
			floor_parallax: !matches!(self, Quality::Low),
		}
	}
}

/// Vegetation (src/world/flora, src/renderer/flora): how much grows, how far it is drawn and how
/// it casts the sun's shadow.

/// Width multiplier of the palm leaflets the game starts with (6 = 34.8 cm on a mature palm).
pub const DEFAULT_LEAFLET_WIDTH: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloraSettings {
	pub enabled: bool,
	/// Share of the reference planting, 1 = as designed; changing it replants the island.
	pub density: f32,
	/// Metres up to which palms and shrubs are drawn, and grass.
	pub draw_distance: f32,
	pub grass_distance: f32,
	/// Multiplies the distances at which plants switch to coarser levels of detail.
	pub detail: f32,
	pub shadows: bool,
	pub grass_shadows: bool,
	/// Texels per side of the sun shadow map, and the metres it covers around the camera.
	pub shadow_resolution: u32,
	pub shadow_extent: f32,
	/// Level of detail of the nearer shadow casters (0 = full, 2 = coarsest).
	pub shadow_level: u32,
	/// Wind on the plants, 0 (still) .. 2 (storm).
	pub wind: f32,
	/// Multiplies the width of the palm leaflets; changing it rebuilds the plant models.
	pub leaflet_width: f32,
}
