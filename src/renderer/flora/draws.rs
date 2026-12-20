//! The indirect draw commands of the vegetation: one per model, level and pass, each owning a
//! range of the visible list as large as the model's instance count (an instance enters a draw at
//! most once). flora_cull.comp only raises the instance counts; the CPU rewrites the template with
//! zero counts every frame.
//!
//! Slots: view `model * 3 + level`, shadow `models * 3 + model * 3 + level`. The grass model is the
//! last one: its view slots 0 and 1 are the near and far tussocks, its shadow slot 0 the near ones.

use super::gpu_layout::{DrawCommand, DRAW_STRIDE, HEADER_SIZE, LEVELS};
use crate::world::flora::library::FloraLibrary;
use crate::world::flora::species::PlantKind;

/// A run of draw commands for one indirect call.
#[derive(Clone, Copy, Debug)]
pub struct DrawRange {
	pub offset: u64,
	pub count: u32,
}

pub struct DrawLayout {
	pub template: Vec<DrawCommand>,
	models: usize,
	grass: usize,
}

impl DrawLayout {
	/// `counts`: instances of every model.
	pub fn new(library: &FloraLibrary, counts: &[u32]) -> Self {
		let models = library.models.len();
		let grass = models - 1;
		assert_eq!(library.models[grass].spec.kind, PlantKind::Grass, "the grass model must come last");
		let mut template = vec![DrawCommand::default(); models * 2 * LEVELS];
		let mut first_instance = 0u32;
		for pass in 0..2 {
			for (index, model) in library.models.iter().enumerate() {
				for level in 0..LEVELS {
					let slot = pass * models * LEVELS + index * LEVELS + level;
					let command = &mut template[slot];
					command.first_instance = first_instance;
					first_instance += counts[index];
					if index == grass {
						let layout = match (pass, level) {
							(0, 0) | (1, 0) => Some(library.grass_near),
							(0, 1) => Some(library.grass_far),
							_ => None,
						};
						if let Some(layout) = layout {
							command.index_count = layout.count;
							command.first_index = layout.first;
						}
					} else {
						command.index_count = model.lods[level].count;
						command.first_index = model.lods[level].first;
						command.vertex_offset = model.vertex_offset as i32;
					}
				}
			}
		}
		Self { template, models, grass }
	}

	fn range(first_slot: usize, count: usize) -> DrawRange {
		DrawRange { offset: HEADER_SIZE + first_slot as u64 * DRAW_STRIDE as u64, count: count as u32 }
	}

	pub fn view_meshes(&self) -> DrawRange {
		Self::range(0, self.grass * LEVELS)
	}

	pub fn view_grass(&self) -> DrawRange {
		Self::range(self.grass * LEVELS, 2)
	}

	pub fn shadow_meshes(&self) -> DrawRange {
		Self::range(self.models * LEVELS, self.grass * LEVELS)
	}

	pub fn shadow_grass(&self) -> DrawRange {
		Self::range(self.models * LEVELS + self.grass * LEVELS, 1)
	}

	pub fn bytes(&self) -> &[u8] {
		bytemuck::cast_slice(&self.template)
	}
}
