//! Geometry clipmap of the terrain: where its levels lie around the camera, and the indexed draws
//! (the mesh itself is generated in terrain.vert from gl_VertexIndex, see `clipmap_indices`).
//!
//! Level k has vertex spacing `finest * 2^k` and M x M quads centred on the camera, snapped to even
//! grid points so the coarser level lines up; it leaves out the square of M/2 x M/2 of its quads
//! that level k - 1 draws. That square sits at M/4 quads from the level's first point, give or take
//! one quad per axis depending on where the camera is: one index range per offset. All snapping is
//! done here, once for all levels, so the levels and their holes always agree.

use ash::vk;
use glam::Vec2;

use super::clipmap_indices::{build_indices, IndexRanges};
use crate::sim::dispatch::{push_wide, Dispatcher};
use crate::vulkan::upload::device_buffer_with_data;
use crate::vulkan::{Buffer, VulkanContext};

/// Quads per side of every clipmap level (multiple of 4).
pub const CLIPMAP_QUADS: u32 = 256;
/// Level k has vertex spacing `finest * 2^k`; seven levels span the whole 160 m domain (213 m).
pub const CLIPMAP_LEVELS: usize = 7;
/// Finest vertex spacing as a fraction of the sim cell (1/8 of 7.8 cm = 1 cm on the finest grid),
/// so footprints and cut lips of the fine relief near the camera are real geometry.
pub const FINEST_SPACING_PER_CELL: f32 = 0.125;

/// GPU profiler stages, one per level (finest first).
const LEVEL_MARKS: [&str; CLIPMAP_LEVELS] = [
	"terrain/level_0",
	"terrain/level_1",
	"terrain/level_2",
	"terrain/level_3",
	"terrain/level_4",
	"terrain/level_5",
	"terrain/level_6",
];

/// Where one level lies this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipmapLevel {
	/// Metres between vertices.
	pub spacing: f32,
	/// First grid point (index on the grid of this spacing, from the grid origin).
	pub first: [i64; 2],
	/// Offset of the hole from M/4 quads (-1, 0 or 1 per axis); None on the finest level.
	pub hole: Option<[i32; 2]>,
}

/// The levels around the camera at `camera` (world x, z). `cell`: metres per sim cell, `domain`:
/// metres per side of the simulated square.
pub fn clipmap_levels(camera: Vec2, cell: f32, domain: f32) -> [ClipmapLevel; CLIPMAP_LEVELS] {
	let half = CLIPMAP_QUADS as i64 / 2;
	let finest = FINEST_SPACING_PER_CELL * cell;
	let origin = -0.5 * domain as f64 + 0.5 * cell as f64;
	let mut centres = [[0i64; 2]; CLIPMAP_LEVELS];
	let mut levels = [ClipmapLevel { spacing: 0.0, first: [0; 2], hole: None }; CLIPMAP_LEVELS];
	for (level, entry) in levels.iter_mut().enumerate() {
		// Exactly as the shader: a power of two times the finest spacing (f32).
		let spacing = finest * (1u32 << level) as f32;
		let index = |at: f32| (at as f64 - origin) / spacing as f64;
		let centre = [2 * (index(camera.x) * 0.5 + 0.5).floor() as i64, 2 * (index(camera.y) * 0.5 + 0.5).floor() as i64];
		centres[level] = centre;
		let hole = (level > 0).then(|| {
			let finer = centres[level - 1];
			[((finer[0] / 2 - centre[0]) as i32).clamp(-1, 1), ((finer[1] / 2 - centre[1]) as i32).clamp(-1, 1)]
		});
		*entry = ClipmapLevel { spacing, first: [centre[0] - half, centre[1] - half], hole };
	}
	levels
}

/// The index buffer of every hole offset, made once.
pub struct TerrainClipmap {
	indices: Buffer,
	ranges: IndexRanges,
}

impl TerrainClipmap {
	pub fn new(context: &VulkanContext, pool: vk::CommandPool) -> Self {
		let (indices, ranges) = build_indices(CLIPMAP_QUADS);
		let indices = device_buffer_with_data(context, pool, bytemuck::cast_slice(&indices), vk::BufferUsageFlags::INDEX_BUFFER);
		Self { indices, ranges }
	}

	/// Records one indexed draw per level with the terrain pipeline (bound, with its descriptor set
	/// and push constants, by the caller), and a GPU profiler stage per level.
	pub fn record(&self, dispatcher: &Dispatcher, camera: Vec2, cell: f32, domain: f32) {
		let context = dispatcher.context;
		let command_buffer = dispatcher.command_buffer;
		unsafe {
			context.device.cmd_bind_index_buffer(command_buffer, self.indices.buffer, 0, vk::IndexType::UINT32);
		}
		for (level, place) in clipmap_levels(camera, cell, domain).iter().enumerate() {
			let constants = push_wide(
				[CLIPMAP_QUADS as f32, CLIPMAP_LEVELS as f32, place.spacing, level as f32],
				[place.first[0] as f32, place.first[1] as f32, 0.0, 0.0],
				[0.0; 4],
			);
			let range = self.ranges.of(place.hole);
			unsafe {
				context.device.cmd_push_constants(
					command_buffer,
					dispatcher.descriptors.pipeline_layout,
					vk::ShaderStageFlags::ALL,
					0,
					bytemuck::cast_slice(&constants),
				);
				context.device.cmd_draw_indexed(command_buffer, range.count, 1, range.first, 0, 0);
			}
			dispatcher.gpu_mark(LEVEL_MARKS[level]);
		}
	}

	pub fn destroy(&self, context: &VulkanContext) {
		self.indices.destroy(context);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_coarser_level_leaves_out_exactly_the_finer_one() {
		let cell = 160.0 / 2048.0;
		for camera in [Vec2::new(0.0, 0.0), Vec2::new(3.217, -11.93), Vec2::new(-40.004, 27.5), Vec2::new(0.0049, 0.0151)] {
			let levels = clipmap_levels(camera, cell, 160.0);
			for k in 1..CLIPMAP_LEVELS {
				let (finer, coarser) = (levels[k - 1], levels[k]);
				let hole = coarser.hole.unwrap();
				let quarter = CLIPMAP_QUADS as i64 / 4;
				for axis in 0..2 {
					// The finer level's first point, on the coarser grid.
					assert_eq!(finer.first[axis] % 2, 0);
					assert_eq!(coarser.first[axis] + quarter + hole[axis] as i64, finer.first[axis] / 2);
				}
			}
		}
	}

	#[test]
	fn levels_are_centred_on_the_camera() {
		let cell = 160.0 / 2048.0;
		let camera = Vec2::new(12.3, -4.56);
		for level in clipmap_levels(camera, cell, 160.0) {
			let origin = -80.0 + 0.5 * cell;
			let centre = origin + (level.first[0] + CLIPMAP_QUADS as i64 / 2) as f32 * level.spacing;
			assert!((centre - camera.x).abs() <= level.spacing * 1.01);
		}
	}
}
