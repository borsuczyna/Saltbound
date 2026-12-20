//! The catalogue of plant models the island is planted with: a few variants of each kind, so
//! neighbours differ, and the detail of their three mesh levels. Proportions follow swash's
//! TreeGen coconut palms (13.5 m, crown radius about 4.7 m, `src/world/flora/manifest.json`)
//! and the shrubs of its lagoon (sea hibiscus, naupaka); the geometry is our own.

use glam::Vec3;

use super::crown_base::SheathDetail;
use super::frond::FrondDetail;
use super::palm::{PalmDetail, PalmParams};
use super::roots::RootDetail;
use super::shrub::{ShrubDetail, ShrubForm, ShrubParams};
use super::trunk::{TrunkDetail, TrunkParams};

/// Mesh levels of detail per model (an impostor may follow as the last level, on the GPU).
pub const MESH_LODS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlantKind {
	Palm,
	YoungPalm,
	Shrub,
	/// Procedural tussocks built in the vertex shader (shaders/flora/grass_blade.glsl).
	Grass,
}

#[derive(Clone, Copy, Debug)]
pub enum ModelBuild {
	Palm(PalmParams),
	Shrub(ShrubParams),
	Grass,
}

#[derive(Clone, Copy, Debug)]
pub struct ModelSpec {
	pub name: &'static str,
	pub kind: PlantKind,
	pub build: ModelBuild,
}

impl ModelSpec {
	/// Lean of the trunk at the foot as built (towards local +X), radians.
	pub fn built_lean(&self) -> f32 {
		match self.build {
			ModelBuild::Palm(palm) => palm.trunk.lean,
			_ => 0.0,
		}
	}
}

fn trunk(height: f32, lean: f32, recovery: f32, bend: f32, base_radius: f32) -> TrunkParams {
	TrunkParams {
		height,
		base_radius,
		top_radius: base_radius * 0.76,
		flare: base_radius * 0.8,
		flare_height: 0.5,
		lean,
		recovery,
		bend,
		wobble: 0.5,
		// Leaf scars 10 cm apart at the foot, 6.5 cm under the crown, as on old coconut trunks (and the
		// bark scan, whose rings shaders/flora/flora_bark_textures.glsl lays onto these).
		ring_spacing: [0.1, 0.065],
		collar: 0.7,
		scar_depth: 0.008,
		crown_swell: 0.3,
	}
}

/// A mature palm; `shape` = (lean, recovery, S bend) of the trunk, radians and share.
fn mature(seed: u64, height: f32, shape: [f32; 3], green: u32, dry: u32, coconuts: u32, hue: f32) -> PalmParams {
	PalmParams {
		seed,
		trunk: trunk(height, shape[0], shape[1], shape[2], 0.18),
		green_fronds: green,
		dry_fronds: dry,
		frond_length: 5.3,
		leaflet_length: 1.05,
		leaflet_width: 0.058,
		sweep: 0.0,
		coconuts,
		tint: Vec3::new(1.0 + hue, 1.0, 1.0 - hue),
	}
}

fn young(seed: u64, height: f32, green: u32, dry: u32, frond_length: f32) -> PalmParams {
	// The short stem is all leaf bases.
	let mut trunk = trunk(height, 0.05, 0.3, 0.0, 0.12);
	trunk.flare = 0.05;
	trunk.collar = height + 1.0;
	trunk.ring_spacing = [0.08, 0.06];
	trunk.scar_depth = 0.004;
	trunk.crown_swell = 0.1;
	trunk.wobble = 0.1;
	PalmParams {
		seed,
		trunk,
		green_fronds: green,
		dry_fronds: dry,
		frond_length,
		leaflet_length: 0.55,
		leaflet_width: 0.06,
		sweep: 1.0,
		coconuts: 0,
		tint: Vec3::new(0.95, 1.05, 0.95),
	}
}

fn naupaka(seed: u64, stems: u32, length: [f32; 2]) -> ShrubParams {
	ShrubParams {
		seed,
		form: ShrubForm::Naupaka,
		stems,
		stem_length: length,
		leaf_length: 0.16,
		leaf_width: 0.075,
		rosette: 12,
		along: 4,
		tint: Vec3::ONE,
	}
}

fn hibiscus(seed: u64, stems: u32, length: [f32; 2]) -> ShrubParams {
	ShrubParams {
		seed,
		form: ShrubForm::Hibiscus,
		stems,
		stem_length: length,
		leaf_length: 0.18,
		leaf_width: 0.16,
		rosette: 4,
		along: 9,
		tint: Vec3::new(0.95, 0.97, 1.0),
	}
}

/// Every model, in model index order. Deterministic: the seeds are part of the catalogue.
pub fn catalogue() -> Vec<ModelSpec> {
	vec![
		ModelSpec { name: "palm_upright", kind: PlantKind::Palm, build: ModelBuild::Palm(mature(11, 11.5, [0.06, 0.5, 0.05], 27, 5, 12, 0.0)) },
		ModelSpec { name: "palm_lean", kind: PlantKind::Palm, build: ModelBuild::Palm(mature(23, 12.5, [0.24, 0.6, 0.08], 26, 4, 10, 0.04)) },
		ModelSpec { name: "palm_bent", kind: PlantKind::Palm, build: ModelBuild::Palm(mature(37, 10.5, [0.42, 0.7, -0.06], 26, 6, 8, -0.03)) },
		ModelSpec { name: "palm_beach", kind: PlantKind::Palm, build: ModelBuild::Palm(mature(41, 12.0, [0.62, 0.78, 0.04], 25, 4, 6, 0.02)) },
		ModelSpec { name: "palm_young_low", kind: PlantKind::YoungPalm, build: ModelBuild::Palm(young(53, 0.22, 6, 4, 1.6)) },
		ModelSpec { name: "palm_young_tall", kind: PlantKind::YoungPalm, build: ModelBuild::Palm(young(67, 0.5, 8, 5, 2.2)) },
		ModelSpec { name: "naupaka_small", kind: PlantKind::Shrub, build: ModelBuild::Shrub(naupaka(71, 7, [0.3, 0.6])) },
		ModelSpec { name: "naupaka_mound", kind: PlantKind::Shrub, build: ModelBuild::Shrub(naupaka(83, 11, [0.45, 0.9])) },
		ModelSpec { name: "naupaka_wide", kind: PlantKind::Shrub, build: ModelBuild::Shrub(naupaka(97, 14, [0.55, 1.1])) },
		ModelSpec { name: "hibiscus", kind: PlantKind::Shrub, build: ModelBuild::Shrub(hibiscus(101, 4, [1.2, 1.8])) },
		ModelSpec { name: "hibiscus_tall", kind: PlantKind::Shrub, build: ModelBuild::Shrub(hibiscus(113, 5, [1.5, 2.2])) },
		ModelSpec { name: "grass", kind: PlantKind::Grass, build: ModelBuild::Grass },
	]
}

/// Leaflet proportions chosen in the Flora tab, applied on top of the catalogue's botany.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeafletShape {
	/// Multiplies the width of every palm leaflet (1 = the catalogue's 5.8 cm on a mature palm).
	pub width: f32,
}

impl Default for LeafletShape {
	fn default() -> Self {
		Self { width: 1.0 }
	}
}

/// The catalogue with the leaflet proportions of `shape`.
pub fn shaped_catalogue(shape: LeafletShape) -> Vec<ModelSpec> {
	let mut specs = catalogue();
	for spec in &mut specs {
		if let ModelBuild::Palm(params) = &mut spec.build {
			params.leaflet_width *= shape.width;
		}
	}
	specs
}

/// Indices of the models of one kind.
pub fn models_of(catalogue: &[ModelSpec], kind: PlantKind) -> Vec<usize> {
	catalogue.iter().enumerate().filter(|(_, spec)| spec.kind == kind).map(|(index, _)| index).collect()
}

pub fn palm_detail(lod: usize) -> PalmDetail {
	match lod {
		0 => PalmDetail {
			trunk: TrunkDetail { sides: 22, rings_per_metre: 4.0, relief_rings: 6.0, relief_height: 3.5 },
			frond: FrondDetail { leaflets: 50, leaflet_segments: 4, rachis_segments: 12, widen: 1.0, solid_rachis: true, folded: true },
			coconut_sides: 10,
			roots: RootDetail { thick: 10, thin: 34, sides: 4, segments: 4 },
			sheath: SheathDetail { rows: 3, columns: 4, boots: 5 },
		},
		1 => PalmDetail {
			trunk: TrunkDetail { sides: 10, rings_per_metre: 2.5, relief_rings: 0.0, relief_height: 0.0 },
			frond: FrondDetail { leaflets: 26, leaflet_segments: 2, rachis_segments: 6, widen: 1.75, solid_rachis: false, folded: false },
			coconut_sides: 6,
			roots: RootDetail { thick: 0, thin: 0, sides: 3, segments: 2 },
			sheath: SheathDetail { rows: 2, columns: 2, boots: 3 },
		},
		_ => PalmDetail {
			trunk: TrunkDetail { sides: 6, rings_per_metre: 0.7, relief_rings: 0.0, relief_height: 0.0 },
			frond: FrondDetail { leaflets: 11, leaflet_segments: 1, rachis_segments: 4, widen: 3.4, solid_rachis: false, folded: false },
			coconut_sides: 0,
			roots: RootDetail { thick: 0, thin: 0, sides: 3, segments: 2 },
			sheath: SheathDetail { rows: 0, columns: 0, boots: 0 },
		},
	}
}

pub fn shrub_detail(lod: usize) -> ShrubDetail {
	match lod {
		0 => ShrubDetail { stem_sides: 5, stem_segments: 8, leaf_rows: 4, leaf_stride: 1 },
		1 => ShrubDetail { stem_sides: 3, stem_segments: 4, leaf_rows: 1, leaf_stride: 1 },
		_ => ShrubDetail { stem_sides: 2, stem_segments: 2, leaf_rows: 1, leaf_stride: 2 },
	}
}
