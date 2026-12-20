// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/DetailField.ts (follow, scroll)
//
//! Where the fine relief lies: a square window of tiles that follows the visitor and wraps around
//! at its edges. Moving it only touches the tiles that leave and enter; the GPU keeps those that
//! leave in a bank and restores those that return (`relief_save.comp`, `relief_restore.comp`).

use glam::Vec2;

/// Texels per side of a tile (SAND_RELIEF_SIDE).
pub const SIDE: i32 = 32;
/// Tiles per side of the domain (SAND_RELIEF_PAGES): texels of DOMAIN / 24576 metres.
pub const PAGES: i32 = 768;
/// Tiles worked on per step (SAND_RELIEF_MAX_JOBS).
pub const MAX_JOBS: usize = 4096;

pub struct ReliefWindow {
	/// Texels per side.
	pub texels: u32,
	/// Tiles per side.
	pub tiles: i32,
	/// Metres per texel.
	pub texel: f32,
	/// Edge of the window (m).
	pub size: f32,
	/// Edge of the area around the centre in which bodies cut exact prints (m).
	pub mapped: f32,
	/// First tile of the window.
	origin: [i32; 2],
	/// Where the relief is wanted.
	target: Vec2,
	/// Tiles that changed their place in this step: old tile x, z, new tile x, z.
	moves: Vec<[i32; 4]>,
}

impl ReliefWindow {
	pub fn new(texels: u32, domain: f32) -> Self {
		let texel = domain / (PAGES * SIDE) as f32;
		let size = texels as f32 * texel;
		let mut window = Self {
			texels,
			tiles: texels as i32 / SIDE,
			texel,
			size,
			mapped: 0.5 * size,
			origin: [0, 0],
			target: Vec2::new(0.0, -2.0),
			moves: Vec::new(),
		};
		window.origin = window.wanted();
		window
	}

	fn tile_side(&self) -> f32 {
		SIDE as f32 * self.texel
	}

	fn wanted(&self) -> [i32; 2] {
		let side = self.tile_side();
		[
			(self.target.x / side).round() as i32 - self.tiles / 2,
			(self.target.y / side).round() as i32 - self.tiles / 2,
		]
	}

	/// Where the relief is wanted, usually below the visitor. Some slack keeps the window from
	/// twitching back and forth.
	pub fn follow(&mut self, at: Vec2) {
		let away = (at - self.target).abs();
		if away.x.max(away.y) > 2.5 * self.tile_side() {
			self.target = at;
		}
	}

	/// Nothing has a history any more: the window may jump.
	pub fn reset(&mut self) {
		self.origin = self.wanted();
		self.moves.clear();
	}

	/// Moves the window towards its target. At most what fits into one step and leaves the mapped
	/// middle inside the old window; a jump across the island takes a few steps. Moves that were not
	/// recorded yet are kept, and the window waits for them.
	pub fn scroll(&mut self) {
		if !self.moves.is_empty() {
			return;
		}
		let [wx, wz] = self.wanted();
		let [ox, oz] = self.origin;
		let limit = (MAX_JOBS as i32 / self.tiles / 2).min(self.tiles / 8);
		let nx = ox + (wx - ox).clamp(-limit, limit);
		let nz = oz + (wz - oz).clamp(-limit, limit);
		if nx == ox && nz == oz {
			return;
		}
		let n = self.tiles;
		let place = |slot: i32, origin: i32| origin + (slot - origin).rem_euclid(n);
		for sz in 0..n {
			let (z0, z1) = (place(sz, oz), place(sz, nz));
			for sx in 0..n {
				let (x0, x1) = (place(sx, ox), place(sx, nx));
				if x0 != x1 || z0 != z1 {
					self.moves.push([x0, z0, x1, z1]);
				}
			}
		}
		debug_assert!(self.moves.len() <= MAX_JOBS);
		self.origin = [nx, nz];
	}

	pub fn moves(&self) -> &[[i32; 4]] {
		&self.moves
	}

	/// The moves of this step were recorded.
	pub fn moved(&mut self) {
		self.moves.clear();
	}

	pub fn origin(&self) -> [i32; 2] {
		self.origin
	}

	pub fn centre(&self) -> Vec2 {
		let side = self.tile_side();
		Vec2::new(
			(self.origin[0] + self.tiles / 2) as f32 * side,
			(self.origin[1] + self.tiles / 2) as f32 * side,
		)
	}

	/// `G.detail`: centre x, centre z, size (m), texels per side.
	pub fn globals(&self) -> [f32; 4] {
		let centre = self.centre();
		[centre.x, centre.y, self.size, self.texels as f32]
	}
}
