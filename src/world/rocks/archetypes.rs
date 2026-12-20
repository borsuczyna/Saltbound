//! Procedural rock archetypes: the eight shape families seen in the reference film
//! (`B:\Saltbound_work\film\rocks\REPORT.md`, section 1). Every archetype lives in the local box
//! [-1, 1]^3 and is evaluated on the GPU by `shaders/rocks/rock_shape.glsl`; the CPU only needs
//! its extents (placement, sand bowls) and mass.

/// Ellipsoid lobe: centre and radii in local units.
pub struct Lobe {
	pub center: [f32; 3],
	pub radii: [f32; 3],
}

/// Joint crack: a narrow slot along a plane, carved down to `depth` below the surface.
pub struct Crack {
	pub normal: [f32; 3],
	pub offset: f32,
	pub half_width: f32,
	pub depth: f32,
	pub wobble: f32,
	pub shoulder: f32,
}

/// Weathering pit (tafoni): a sphere subtracted from the surface.
pub struct Pit {
	pub center: [f32; 3],
	pub radius: f32,
}

pub struct RockArchetype {
	pub name: &'static str,
	pub lobes: &'static [Lobe],
	pub cracks: &'static [Crack],
	pub pits: &'static [Pit],
	/// Random planes of the rounded polytope that flattens weathered faces.
	pub facet_count: u32,
	pub facet_inset: f32,
	pub facet_rounding: f32,
	/// Low-frequency lumps: amplitude and wavelength (local units).
	pub lump_amplitude: f32,
	pub lump_wavelength: f32,
	/// Fine relief amplitude (local units), wavelength 0.09.
	pub fine_relief: f32,
	/// Height of the flat base the rock rests on (local units).
	pub base_height: f32,
	/// Smooth-union radius between lobes.
	pub blend_radius: f32,
	pub seed: f32,
}

const NO_CRACKS: &[Crack] = &[];
const NO_PITS: &[Pit] = &[];

/// Rock density of granite (kg / m^3).
pub const GRANITE_DENSITY: f32 = 2650.0;

pub const ARCHETYPES: &[RockArchetype] = &[
	// Four pillows separated by two crossing joints (film 182 s left, 300 s left).
	RockArchetype {
		name: "pillow_cross",
		lobes: &[
			Lobe { center: [0.28, 0.0, 0.25], radii: [0.56, 0.50, 0.52] },
			Lobe { center: [-0.28, 0.03, 0.24], radii: [0.56, 0.52, 0.52] },
			Lobe { center: [0.27, -0.02, -0.25], radii: [0.58, 0.48, 0.52] },
			Lobe { center: [-0.28, 0.0, -0.25], radii: [0.56, 0.51, 0.54] },
		],
		cracks: &[
			Crack { normal: [0.995, 0.0, 0.08], offset: 0.0, half_width: 0.016, depth: 0.20, wobble: 0.06, shoulder: 0.09 },
			Crack { normal: [0.05, 0.0, 0.998], offset: 0.02, half_width: 0.014, depth: 0.18, wobble: 0.06, shoulder: 0.09 },
		],
		pits: NO_PITS,
		facet_count: 12,
		facet_inset: 0.12,
		facet_rounding: 0.07,
		lump_amplitude: 0.045,
		lump_wavelength: 0.55,
		fine_relief: 0.006,
		base_height: -0.32,
		blend_radius: 0.20,
		seed: 0.13,
	},
	// Rounded faceted boulder split by one joint (film 92 s, 50 s).
	RockArchetype {
		name: "split_boulder",
		lobes: &[
			Lobe { center: [-0.28, 0.0, 0.02], radii: [0.58, 0.56, 0.62] },
			Lobe { center: [0.30, 0.03, -0.03], radii: [0.56, 0.54, 0.58] },
		],
		cracks: &[Crack {
			normal: [0.97, 0.0, 0.24],
			offset: 0.01,
			half_width: 0.024,
			depth: 0.45,
			wobble: 0.06,
			shoulder: 0.06,
		}],
		pits: NO_PITS,
		facet_count: 14,
		facet_inset: 0.14,
		facet_rounding: 0.06,
		lump_amplitude: 0.04,
		lump_wavelength: 0.5,
		fine_relief: 0.007,
		base_height: -0.36,
		blend_radius: 0.10,
		seed: 0.29,
	},
	// Tall rounded block without joints (film 180 s right, 50 s foreground).
	RockArchetype {
		name: "egg_block",
		lobes: &[
			Lobe { center: [0.0, 0.0, 0.0], radii: [0.64, 0.76, 0.58] },
			Lobe { center: [0.10, -0.20, 0.05], radii: [0.60, 0.50, 0.55] },
		],
		cracks: NO_CRACKS,
		pits: NO_PITS,
		facet_count: 14,
		facet_inset: 0.16,
		facet_rounding: 0.06,
		lump_amplitude: 0.04,
		lump_wavelength: 0.4,
		fine_relief: 0.007,
		base_height: -0.58,
		blend_radius: 0.10,
		seed: 0.47,
	},
	// Low slab-like cobble (film 1 s foreground, 306 s left).
	RockArchetype {
		name: "slab",
		lobes: &[
			Lobe { center: [0.0, 0.0, 0.0], radii: [0.86, 0.40, 0.68] },
			Lobe { center: [0.25, 0.05, 0.10], radii: [0.60, 0.38, 0.55] },
		],
		cracks: NO_CRACKS,
		pits: NO_PITS,
		facet_count: 11,
		facet_inset: 0.12,
		facet_rounding: 0.07,
		lump_amplitude: 0.035,
		lump_wavelength: 0.4,
		fine_relief: 0.006,
		base_height: -0.26,
		blend_radius: 0.10,
		seed: 0.61,
	},
	// Angular wedge with sharper facets (film 33 s, 42 s).
	RockArchetype {
		name: "wedge",
		lobes: &[Lobe { center: [0.0, 0.0, 0.0], radii: [0.72, 0.62, 0.64] }],
		cracks: NO_CRACKS,
		pits: NO_PITS,
		facet_count: 9,
		facet_inset: 0.20,
		facet_rounding: 0.05,
		lump_amplitude: 0.03,
		lump_wavelength: 0.4,
		fine_relief: 0.006,
		base_height: -0.42,
		blend_radius: 0.10,
		seed: 0.83,
	},
	// Broad lumpy boulder with weathering pits (film 264 s, 104 s).
	RockArchetype {
		name: "tafoni",
		lobes: &[
			Lobe { center: [-0.35, 0.0, 0.0], radii: [0.55, 0.45, 0.60] },
			Lobe { center: [0.30, 0.02, 0.10], radii: [0.60, 0.42, 0.55] },
			Lobe { center: [0.0, 0.05, -0.30], radii: [0.50, 0.40, 0.45] },
		],
		cracks: NO_CRACKS,
		pits: &[
			Pit { center: [0.15, 0.05, 0.62], radius: 0.14 },
			Pit { center: [-0.52, 0.10, 0.46], radius: 0.10 },
			Pit { center: [0.66, 0.0, 0.28], radius: 0.12 },
			Pit { center: [-0.20, 0.36, 0.20], radius: 0.08 },
		],
		facet_count: 10,
		facet_inset: 0.10,
		facet_rounding: 0.10,
		lump_amplitude: 0.06,
		lump_wavelength: 0.35,
		fine_relief: 0.008,
		base_height: -0.30,
		blend_radius: 0.14,
		seed: 0.37,
	},
	// Elongated loaf with one transverse joint (film 306 s bottom right).
	RockArchetype {
		name: "loaf",
		lobes: &[
			Lobe { center: [0.0, 0.0, 0.0], radii: [0.88, 0.46, 0.52] },
			Lobe { center: [-0.30, 0.02, 0.06], radii: [0.55, 0.44, 0.48] },
		],
		cracks: &[Crack {
			normal: [1.0, 0.0, 0.05],
			offset: 0.14,
			half_width: 0.018,
			depth: 0.30,
			wobble: 0.04,
			shoulder: 0.05,
		}],
		pits: NO_PITS,
		facet_count: 11,
		facet_inset: 0.12,
		facet_rounding: 0.07,
		lump_amplitude: 0.035,
		lump_wavelength: 0.45,
		fine_relief: 0.006,
		base_height: -0.32,
		blend_radius: 0.10,
		seed: 0.71,
	},
	// Smooth egg-shaped cobble, the liftable kind (film 136 s, 50 s).
	RockArchetype {
		name: "cobble",
		lobes: &[Lobe { center: [0.0, 0.0, 0.0], radii: [0.80, 0.56, 0.64] }],
		cracks: NO_CRACKS,
		pits: NO_PITS,
		facet_count: 9,
		facet_inset: 0.08,
		facet_rounding: 0.14,
		lump_amplitude: 0.02,
		lump_wavelength: 0.5,
		fine_relief: 0.004,
		base_height: -0.44,
		blend_radius: 0.10,
		seed: 0.91,
	},
];

impl RockArchetype {
	/// Horizontal half extents (x, z) of the lobe union in local units.
	pub fn horizontal_extent(&self) -> [f32; 2] {
		let mut extent = [0.0f32; 2];
		for lobe in self.lobes {
			extent[0] = extent[0].max(lobe.center[0].abs() + lobe.radii[0]);
			extent[1] = extent[1].max(lobe.center[2].abs() + lobe.radii[2]);
		}
		extent
	}

	/// Top of the lobe union in local units.
	pub fn top_height(&self) -> f32 {
		self.lobes.iter().map(|lobe| lobe.center[1] + lobe.radii[1]).fold(f32::MIN, f32::max)
	}

	/// Radius of a sphere around the local origin that contains the whole shape, in local units.
	pub fn bounding_radius(&self) -> f32 {
		let lobe_reach = self
			.lobes
			.iter()
			.map(|lobe| {
				let center = glam::Vec3::from(lobe.center);
				center.length() + lobe.radii.iter().copied().fold(0.0, f32::max)
			})
			.fold(0.0, f32::max);
		(lobe_reach + self.lump_amplitude + 0.04).min(3.0f32.sqrt())
	}

	/// Approximate volume in local units: the lobes' union estimated by their largest ellipsoid
	/// plus half of the others, clipped by the flat base.
	pub fn approximate_volume(&self) -> f32 {
		let ellipsoid = |lobe: &Lobe| 4.0 / 3.0 * std::f32::consts::PI * lobe.radii[0] * lobe.radii[1] * lobe.radii[2];
		let mut volumes: Vec<f32> = self.lobes.iter().map(ellipsoid).collect();
		volumes.sort_by(|a, b| b.total_cmp(a));
		let union: f32 = volumes[0] + volumes[1..].iter().map(|volume| 0.5 * volume).sum::<f32>();
		let height = self.top_height() - self.lobes.iter().map(|lobe| lobe.center[1] - lobe.radii[1]).fold(f32::MAX, f32::min);
		let kept = ((self.top_height() - self.base_height) / height).clamp(0.3, 1.0);
		union * kept
	}
}

