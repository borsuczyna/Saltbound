//! Builds the meshes of every model of the catalogue at every level of detail into one vertex and
//! one index list, as the renderer uploads them: indices stay local to their model (each draw
//! adds the model's vertex offset). Also lays out the index ranges of the procedural grass and
//! of the impostor quad, which have no vertices of their own.

use glam::Vec3;
use rayon::prelude::*;

use super::mesh::{FloraVertex, MeshBuilder};
use super::palm::build_palm;
use super::shrub::build_shrub;
use super::species::{catalogue, palm_detail, shrub_detail, ModelBuild, ModelSpec, PlantKind, MESH_LODS};
use super::trunk::TrunkAxis;

/// A range of the shared index list.
#[derive(Clone, Copy, Debug, Default)]
pub struct IndexRange {
	pub first: u32,
	pub count: u32,
}

/// One model as the GPU sees it, local metres at scale 1.
#[derive(Clone, Debug)]
pub struct FloraModel {
	pub spec: ModelSpec,
	pub lods: [IndexRange; MESH_LODS],
	pub vertex_offset: u32,
	/// Bounding sphere.
	pub centre: Vec3,
	pub radius: f32,
	pub height: f32,
	/// Crown centre and radius (the whole plant for shrubs).
	pub crown_centre: Vec3,
	pub crown_radius: f32,
	/// Trunk axis of palms, for their colliders.
	pub trunk: Option<TrunkAxis>,
	pub triangles: [usize; MESH_LODS],
}

/// Procedural tussocks: blades of `rows` rows of two vertices; vertex id = blade * rows * 2 + row * 2 + side.
#[derive(Clone, Copy, Debug)]
pub struct GrassLayout {
	pub blades: u32,
	pub segments: u32,
	pub range: IndexRange,
}

pub const GRASS_NEAR: (u32, u32) = (28, 4);
pub const GRASS_FAR: (u32, u32) = (10, 2);

pub struct FloraLibrary {
	pub models: Vec<FloraModel>,
	pub vertices: Vec<FloraVertex>,
	pub indices: Vec<u32>,
	pub grass_near: GrassLayout,
	pub grass_far: GrassLayout,
	/// Two triangles over the corners 0..3 of a quad.
	pub quad: IndexRange,
}

struct BuiltLod {
	mesh: MeshBuilder,
	trunk: Option<TrunkAxis>,
	crown: Option<(Vec3, f32)>,
}

fn build_lod(spec: &ModelSpec, lod: usize) -> BuiltLod {
	let mut mesh = MeshBuilder::default();
	match spec.build {
		ModelBuild::Palm(params) => {
			let (axis, crown) = build_palm(&mut mesh, &params, &palm_detail(lod));
			BuiltLod { mesh, trunk: Some(axis), crown: Some((crown.centre, crown.radius)) }
		}
		ModelBuild::Shrub(params) => {
			build_shrub(&mut mesh, &params, &shrub_detail(lod));
			BuiltLod { mesh, trunk: None, crown: None }
		}
		ModelBuild::Grass => BuiltLod { mesh, trunk: None, crown: None },
	}
}

fn grass_indices(blades: u32, segments: u32) -> Vec<u32> {
	let rows = segments + 1;
	let mut indices = Vec::new();
	for blade in 0..blades {
		let first = blade * rows * 2;
		for row in 0..segments {
			let a = first + row * 2;
			indices.extend_from_slice(&[a, a + 1, a + 2, a + 2, a + 1, a + 3]);
		}
	}
	indices
}

impl FloraLibrary {
	pub fn generate() -> Self {
		let specs = catalogue();
		let built: Vec<Vec<BuiltLod>> =
			specs.par_iter().map(|spec| (0..MESH_LODS).into_par_iter().map(|lod| build_lod(spec, lod)).collect()).collect();

		let mut vertices = Vec::new();
		let mut indices = Vec::new();
		let mut models = Vec::new();
		for (spec, lods) in specs.iter().zip(built) {
			let vertex_offset = vertices.len() as u32;
			let mut ranges = [IndexRange::default(); MESH_LODS];
			let mut triangles = [0; MESH_LODS];
			let (lower, upper) = lods[0].mesh.bounds();
			for (lod, built_lod) in lods.iter().enumerate() {
				let base = vertices.len() as u32 - vertex_offset;
				ranges[lod] = IndexRange { first: indices.len() as u32, count: built_lod.mesh.indices.len() as u32 };
				triangles[lod] = built_lod.mesh.triangle_count();
				indices.extend(built_lod.mesh.indices.iter().map(|index| index + base));
				vertices.extend_from_slice(&built_lod.mesh.vertices);
			}
			let (centre, radius, height) = if spec.kind == PlantKind::Grass {
				(Vec3::new(0.0, 0.3, 0.0), 0.6, 0.7)
			} else {
				let centre = 0.5 * (lower + upper);
				(centre, 0.5 * (upper - lower).length(), upper.y)
			};
			let (crown_centre, crown_radius) = lods[0].crown.unwrap_or((centre, radius));
			models.push(FloraModel {
				spec: *spec,
				lods: ranges,
				vertex_offset,
				centre,
				radius,
				height,
				crown_centre,
				crown_radius,
				trunk: lods[0].trunk.clone(),
				triangles,
			});
		}

		let mut section = |list: Vec<u32>| {
			let range = IndexRange { first: indices.len() as u32, count: list.len() as u32 };
			indices.extend(list);
			range
		};
		let grass_near = GrassLayout { blades: GRASS_NEAR.0, segments: GRASS_NEAR.1, range: section(grass_indices(GRASS_NEAR.0, GRASS_NEAR.1)) };
		let grass_far = GrassLayout { blades: GRASS_FAR.0, segments: GRASS_FAR.1, range: section(grass_indices(GRASS_FAR.0, GRASS_FAR.1)) };
		let quad = section(vec![0, 1, 2, 2, 1, 3]);
		Self { models, vertices, indices, grass_near, grass_far, quad }
	}

	pub fn model_index(&self, name: &str) -> Option<usize> {
		self.models.iter().position(|model| model.spec.name == name)
	}
}
