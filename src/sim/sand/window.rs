//! Placement of the toroidal sand detail window around the player.

use glam::{IVec2, Vec2};

/// Detail texels per sim cell along each axis (must match DETAIL_TEXELS_PER_CELL in GLSL).
pub const TEXELS_PER_CELL: u32 = 8;

/// Detail texels per side for a sim grid resolution (power of two).
pub fn detail_resolution_for(sim_resolution: u32) -> u32 {
	if sim_resolution >= 1536 {
		2048
	} else {
		1024
	}
}

pub struct DetailWindow {
	/// Detail texels per side.
	pub resolution: u32,
	/// Sim cells per side covered by the window.
	pub cells: u32,
	sim_resolution: u32,
	cell_size: f32,
	/// First sim cell of the window this frame.
	origin_cell: IVec2,
	/// First sim cell of the window when the detail grid was last synchronised.
	synced_origin_cell: Option<IVec2>,
}

impl DetailWindow {
	pub fn new(sim_resolution: u32, domain_size: f32) -> Self {
		let resolution = detail_resolution_for(sim_resolution);
		Self {
			resolution,
			cells: resolution / TEXELS_PER_CELL,
			sim_resolution,
			cell_size: domain_size / sim_resolution as f32,
			origin_cell: IVec2::ZERO,
			synced_origin_cell: None,
		}
	}

	pub fn texel_size(&self) -> f32 {
		self.cell_size / TEXELS_PER_CELL as f32
	}

	pub fn reset(&mut self) {
		self.synced_origin_cell = None;
	}

	/// Re-centres the window when the focus point has moved more than an eighth of the window
	/// away from its centre (hysteresis keeps the window still while the player stands around).
	pub fn update(&mut self, focus: Vec2) {
		let half_domain = 0.5 * self.cell_size * self.sim_resolution as f32;
		let focus_cell = (focus + Vec2::splat(half_domain)) / self.cell_size;
		let half_cells = self.cells as i32 / 2;
		let centre = self.origin_cell + IVec2::splat(half_cells);
		let offset = focus_cell - centre.as_vec2();
		let threshold = self.cells as f32 / 8.0;
		if self.synced_origin_cell.is_some() && offset.abs().max_element() < threshold {
			return;
		}

		let max_origin = self.sim_resolution as i32 - self.cells as i32;
		let desired = focus_cell.floor().as_ivec2() - IVec2::splat(half_cells);
		self.origin_cell = desired.clamp(IVec2::ZERO, IVec2::splat(max_origin.max(0)));
	}

	pub fn origin_cell(&self) -> IVec2 {
		self.origin_cell
	}

	/// Origin of the previous synchronisation and whether everything must be rebuilt.
	pub fn previous_origin(&self) -> (IVec2, bool) {
		match self.synced_origin_cell {
			Some(origin) => (origin, false),
			None => (self.origin_cell, true),
		}
	}

	pub fn mark_synced(&mut self) {
		self.synced_origin_cell = Some(self.origin_cell);
	}

	/// `G.detail`: origin in global detail texels, texel size, texels per side.
	pub fn globals(&self) -> [f32; 4] {
		let origin = self.origin_cell * TEXELS_PER_CELL as i32;
		[origin.x as f32, origin.y as f32, self.texel_size(), self.resolution as f32]
	}

	/// Half the side of the simulation domain (m): world XZ spans [-half, half].
	pub fn half_domain(&self) -> f32 {
		0.5 * self.cell_size * self.sim_resolution as f32
	}

	/// Global detail texel index of the window's first texel.
	pub fn origin_texel(&self) -> IVec2 {
		self.origin_cell * TEXELS_PER_CELL as i32
	}

	/// Workgroups covering one invocation per window sim cell (8 x 8 groups).
	pub fn cell_groups(&self) -> [u32; 3] {
		let count = self.cells.div_ceil(8);
		[count, count, 1]
	}

	/// Workgroups covering one invocation per detail texel (8 x 8 groups).
	pub fn texel_groups(&self) -> [u32; 3] {
		let count = self.resolution.div_ceil(8);
		[count, count, 1]
	}
}
