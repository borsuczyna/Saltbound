//! The pieces a plant falls apart into when it is dug out (docs/flora.md, Interaction): every stem
//! of a shrub with its leaves (a sprig) and clumps of grass blades (tufts). Sprigs come from the
//! flora generator itself (`shrub::build_shrub_parts`), for every shrub of the catalogue, between
//! the near and the middle level of detail and in model space (origin at the foot), so the pieces
//! start exactly where the stems of the plant stood. Tufts are grown here like the blades of the
//! tussock shader (`shaders/flora/flora_grass_blade.glsl`).
//!
//! Mesh coordinates as the litter shaders read them: u along the part; v across a leaf + 2 on the
//! leaves of a sprig, across the stem on its wood, the seed of the blade on a tuft (below 0.2 the
//! blade is dead straw).

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use super::litter_kinds::{SPRIG_VARIANTS, TUFT_VARIANTS};
use super::mesh_builder::{LitterVertex, MeshBuilder, Seeded};
use crate::world::flora::mesh::{FloraVertex, Material, MeshBuilder as FloraMesh};
use crate::world::flora::shrub::{build_shrub_parts, ShrubDetail};
use crate::world::flora::species::{catalogue, ModelBuild};

/// Detail of the sprigs: the stems of the middle level, the cupped leaves of the near one.
const SPRIG_DETAIL: ShrubDetail = ShrubDetail { stem_sides: 4, stem_segments: 4, leaf_rows: 2, leaf_stride: 1 };
/// Fresh green wood, kg/m^3.
const GREEN_WOOD: f32 = 800.0;
/// Fresh fleshy leaves, kg per square metre of blade.
const LEAF_MASS: f32 = 0.25;
/// Clumps a tussock falls apart into.
pub const TUFTS_PER_TUSSOCK: usize = 3;
/// Longest blade and blade width of the tussock shader (GRASS_LENGTH, GRASS_WIDTH), m at scale 1.
const BLADE_LENGTH: f32 = 0.52;
const BLADE_WIDTH: f32 = 0.009;
/// A tuft is a handful of blades and the sand in their roots, kg at scale 1.
const TUFT_MASS: f32 = 0.015;

/// A piece of a plant as a litter mesh, in its own frame, and its mass.
pub struct PlantPiece {
	pub mesh: MeshBuilder,
	/// kg at scale 1.
	pub mass: f32,
}

/// Which sprigs belong to which model of the flora catalogue.
#[derive(Clone, Debug, Default)]
pub struct PlantPieceTable {
	/// Per catalogue model: its first sprig variant and how many stems it has (None: not a shrub).
	sprigs: Vec<Option<(u32, u32)>>,
}

impl PlantPieceTable {
	/// The sprig variants of catalogue model `model`, if it is a shrub.
	pub fn sprigs_of(&self, model: u32) -> Option<std::ops::Range<u32>> {
		self.sprigs.get(model as usize).copied().flatten().map(|(first, count)| first..first + count)
	}
}

/// Every sprig of every shrub of the catalogue, in catalogue order (the variants of
/// `LitterKind::Sprig`), and the table of which model they belong to.
pub fn sprigs() -> (Vec<PlantPiece>, PlantPieceTable) {
	let mut pieces = Vec::new();
	let mut table = PlantPieceTable::default();
	for spec in catalogue() {
		let ModelBuild::Shrub(params) = spec.build else {
			table.sprigs.push(None);
			continue;
		};
		let parts = build_shrub_parts(&params, &SPRIG_DETAIL);
		table.sprigs.push(Some((pieces.len() as u32, parts.len() as u32)));
		pieces.extend(parts.into_iter().map(|part| sprig(&part.mesh, part.wood_volume)));
	}
	debug_assert_eq!(pieces.len(), SPRIG_VARIANTS as usize);
	(pieces, table)
}

/// A stem with its leaves, unindexed for the litter shaders, and its mass.
fn sprig(flora: &FloraMesh, wood_volume: f32) -> PlantPiece {
	let mut mesh = MeshBuilder::default();
	let mut leaf_area = 0.0;
	let vertex = |source: &FloraVertex| {
		let leaf = source.material_id() == Material::ShrubLeaf as u8;
		let across = source.across() + if leaf { 2.0 } else { 0.0 };
		LitterVertex { position: source.position(), normal: source.normal(), uv: Vec2::new(source.param.clamp(0.0, 1.0), across) }
	};
	for triangle in flora.indices.chunks_exact(3) {
		let corners = [0, 1, 2].map(|k| vertex(&flora.vertices[triangle[k] as usize]));
		if corners[0].uv.y > 1.5 {
			leaf_area += 0.5 * (corners[1].position - corners[0].position).cross(corners[2].position - corners[0].position).length();
		}
		mesh.vertices.extend_from_slice(&corners);
	}
	PlantPiece { mesh, mass: wood_volume * GREEN_WOOD + leaf_area * LEAF_MASS }
}

/// A clump of marram blades, arching out from its foot at the origin.
pub fn tuft(variant: u32) -> PlantPiece {
	let mut random = Seeded::new(0x7af7_0000 ^ variant as u64);
	let mut mesh = MeshBuilder::default();
	let blades = 8 + variant as usize % TUFT_VARIANTS as usize;
	let turn = random.range(0.0, TAU);
	for blade in 0..blades {
		let angle = turn + TAU * (blade as f32 * 0.618_034 + 0.15 * random.unit());
		let away = Vec3::new(angle.cos(), 0.0, angle.sin());
		let across = Vec3::new(-away.z, 0.0, away.x);
		let base = away * random.range(0.0, 0.035);
		let dead = random.unit() < 0.2;
		let seed = if dead { random.range(0.0, 0.2) } else { random.range(0.2, 1.0) };
		let length = BLADE_LENGTH * random.range(0.45, 1.0);
		let arch = random.range(0.3, 1.0) + if dead { 0.9 } else { 0.0 };
		let first = mesh.vertices.len();
		// Constant curvature, as in the shader: the blade turns by `arch` from foot to tip.
		mesh.surface(4, 1, false, |u, v| {
			let turned = arch * u;
			let offset = (away * (1.0 - turned.cos()) + Vec3::Y * turned.sin()) * (length / arch);
			let width = BLADE_WIDTH * (1.0 - 0.8 * ((u - 0.4) / 0.6).clamp(0.0, 1.0));
			base + offset + across * ((v - 0.5) * width)
		});
		for vertex in &mut mesh.vertices[first..] {
			vertex.uv.y = seed;
		}
	}
	PlantPiece { mesh, mass: TUFT_MASS }
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::world::flora::species::PlantKind;

	#[test]
	fn every_stem_of_every_shrub_is_a_sprig() {
		let (pieces, table) = sprigs();
		assert_eq!(pieces.len(), SPRIG_VARIANTS as usize);
		let shrubs: Vec<usize> = catalogue().iter().enumerate().filter(|(_, spec)| spec.kind == PlantKind::Shrub).map(|(index, _)| index).collect();
		let mut next = 0;
		for model in shrubs {
			let range = table.sprigs_of(model as u32).expect("a shrub has sprigs");
			assert_eq!(range.start, next);
			assert!(range.len() >= 4);
			next = range.end;
		}
		assert_eq!(next, SPRIG_VARIANTS);
		assert!(table.sprigs_of(0).is_none(), "a palm does not fall apart");
		for piece in &pieces {
			assert!(piece.mass > 0.01 && piece.mass < 3.0, "sprig of {} kg", piece.mass);
			assert!(piece.mesh.vertices.iter().any(|v| v.uv.y > 1.5), "a sprig has leaves");
			assert!(piece.mesh.vertices.iter().all(|v| v.position.is_finite() && v.normal.is_finite()));
		}
	}

	#[test]
	fn tufts_stand_on_their_foot() {
		for variant in 0..TUFT_VARIANTS {
			let piece = tuft(variant);
			let lowest = piece.mesh.vertices.iter().map(|v| v.position.y).fold(f32::INFINITY, f32::min);
			let highest = piece.mesh.vertices.iter().map(|v| v.position.y).fold(f32::NEG_INFINITY, f32::max);
			assert!(lowest.abs() < 1.0e-5 && highest > 0.1 && highest < BLADE_LENGTH);
		}
	}
}
