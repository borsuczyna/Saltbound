//! The catalogue of plant models the island is planted with: a few variants of each kind, so
//! neighbours differ, and the detail of their three mesh levels. Proportions follow swash's
//! TreeGen coconut palms (13.5 m, crown radius about 4.7 m, `src/world/flora/manifest.json`)
//! and the shrubs of its lagoon (sea hibiscus, naupaka); the geometry is our own.

use glam::Vec3;

use super::frond::FrondDetail;
use super::palm::{PalmDetail, PalmParams};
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

fn trunk(height: f32, lean: f32, recovery: f32, base_radius: f32) -> TrunkParams {
	TrunkParams {
		height,
		base_radius,
		top_radius: base_radius * 0.78,
		flare: base_radius * 0.75,
		flare_height: 0.45,
		lean,
		recovery,
		wobble: 0.35,
		ring_spacing: [0.3, 0.12],
		collar: 0.55,
	}
}

#[allow(clippy::too_many_arguments)]
fn mature(seed: u64, height: f32, lean: f32, recovery: f32, green: u32, dry: u32, coconuts: u32, hue: f32) -> PalmParams {
	PalmParams {
		seed,
		trunk: trunk(height, lean, recovery, 0.17),
		green_fronds: green,
		dry_fronds: dry,
		frond_length: 5.0,
		leaflet_length: 0.92,
		sweep: 0.0,
		coconuts,
		tint: Vec3::new(1.0 + hue, 1.0, 1.0 - hue),
	}
}

fn young(seed: u64, height: f32, green: u32, dry: u32, frond_length: f32) -> PalmParams {
	let mut trunk = trunk(height, 0.05, 0.3, 0.2);
	trunk.flare = 0.12;
	trunk.collar = height * 0.6;
	trunk.ring_spacing = [0.08, 0.06];
	PalmParams {
		seed,
		trunk,
		green_fronds: green,
		dry_fronds: dry,
		frond_length,
		leaflet_length: 0.7,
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
		leaf_length: 0.13,
		leaf_width: 0.058,
		rosette: 11,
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
		leaf_length: 0.16,
		leaf_width: 0.14,
		rosette: 4,
		along: 9,
		tint: Vec3::new(0.95, 0.97, 1.0),
	}
}

/// Every model, in model index order. Deterministic: the seeds are part of the catalogue.
pub fn catalogue() -> Vec<ModelSpec> {
	vec![
		ModelSpec { name: "palm_upright", kind: PlantKind::Palm, build: ModelBuild::Palm(mature(11, 11.5, 0.06, 0.5, 24, 4, 12, 0.0)) },
		ModelSpec { name: "palm_lean", kind: PlantKind::Palm, build: ModelBuild::Palm(mature(23, 12.5, 0.24, 0.6, 22, 3, 10, 0.04)) },
		ModelSpec { name: "palm_bent", kind: PlantKind::Palm, build: ModelBuild::Palm(mature(37, 10.5, 0.42, 0.65, 23, 5, 8, -0.03)) },
		ModelSpec { name: "palm_beach", kind: PlantKind::Palm, build: ModelBuild::Palm(mature(41, 12.0, 0.62, 0.72, 21, 3, 6, 0.02)) },
		ModelSpec { name: "palm_young_low", kind: PlantKind::YoungPalm, build: ModelBuild::Palm(young(53, 0.6, 12, 9, 2.6)) },
		ModelSpec { name: "palm_young_tall", kind: PlantKind::YoungPalm, build: ModelBuild::Palm(young(67, 1.5, 14, 8, 3.2)) },
		ModelSpec { name: "naupaka_small", kind: PlantKind::Shrub, build: ModelBuild::Shrub(naupaka(71, 7, [0.3, 0.6])) },
		ModelSpec { name: "naupaka_mound", kind: PlantKind::Shrub, build: ModelBuild::Shrub(naupaka(83, 11, [0.45, 0.9])) },
		ModelSpec { name: "naupaka_wide", kind: PlantKind::Shrub, build: ModelBuild::Shrub(naupaka(97, 14, [0.55, 1.1])) },
		ModelSpec { name: "hibiscus", kind: PlantKind::Shrub, build: ModelBuild::Shrub(hibiscus(101, 4, [1.2, 1.8])) },
		ModelSpec { name: "hibiscus_tall", kind: PlantKind::Shrub, build: ModelBuild::Shrub(hibiscus(113, 5, [1.5, 2.2])) },
		ModelSpec { name: "grass", kind: PlantKind::Grass, build: ModelBuild::Grass },
	]
}

/// Indices of the models of one kind.
pub fn models_of(catalogue: &[ModelSpec], kind: PlantKind) -> Vec<usize> {
	catalogue.iter().enumerate().filter(|(_, spec)| spec.kind == kind).map(|(index, _)| index).collect()
}

pub fn palm_detail(lod: usize) -> PalmDetail {
	match lod {
		0 => PalmDetail {
			trunk: TrunkDetail { sides: 14, rings_per_metre: 3.0 },
			frond: FrondDetail { leaflets: 44, leaflet_segments: 3, rachis_segments: 10, widen: 1.0, solid_rachis: true },
			coconut_sides: 10,
		},
		1 => PalmDetail {
			trunk: TrunkDetail { sides: 8, rings_per_metre: 1.5 },
			frond: FrondDetail { leaflets: 24, leaflet_segments: 2, rachis_segments: 6, widen: 1.55, solid_rachis: false },
			coconut_sides: 6,
		},
		_ => PalmDetail {
			trunk: TrunkDetail { sides: 6, rings_per_metre: 0.6 },
			frond: FrondDetail { leaflets: 11, leaflet_segments: 1, rachis_segments: 4, widen: 2.6, solid_rachis: false },
			coconut_sides: 0,
		},
	}
}

pub fn shrub_detail(lod: usize) -> ShrubDetail {
	match lod {
		0 => ShrubDetail { stem_sides: 5, stem_segments: 8, leaf_rows: 3, leaf_stride: 1 },
		1 => ShrubDetail { stem_sides: 3, stem_segments: 4, leaf_rows: 1, leaf_stride: 1 },
		_ => ShrubDetail { stem_sides: 2, stem_segments: 2, leaf_rows: 1, leaf_stride: 2 },
	}
}
