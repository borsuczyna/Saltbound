//! Index buffer of the terrain clipmap (terrain_clipmap.rs): the grid points of a level are numbered
//! row by row, `z * (M + 1) + x`, and each quad is two triangles with the same corners and diagonal
//! as before (corner (1, 0) to (0, 1)). One range lists every quad (the finest level); nine more
//! leave out the M/2 x M/2 square of the finer level at M/4 quads from the first point, shifted by
//! -1, 0 or 1 quad per axis.
//!
//! Quads are listed in bands of `BAND` rows, column by column, so the GPU finds most corners of a
//! quad among the points it shaded just before.

/// Rows of quads per band.
const BAND: u32 = 8;

/// A range of the index buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndexRange {
	pub first: u32,
	pub count: u32,
}

/// Where the ranges of the index buffer lie.
pub struct IndexRanges {
	full: IndexRange,
	/// By hole offset: (z + 1) * 3 + (x + 1).
	holed: [IndexRange; 9],
}

impl IndexRanges {
	/// The range of a level whose hole is offset by `hole` (None: no hole).
	pub fn of(&self, hole: Option<[i32; 2]>) -> IndexRange {
		match hole {
			None => self.full,
			Some([x, z]) => self.holed[((z.clamp(-1, 1) + 1) * 3 + x.clamp(-1, 1) + 1) as usize],
		}
	}
}

/// Every range of a clipmap level of `quads` per side, one after the other.
pub fn build_indices(quads: u32) -> (Vec<u32>, IndexRanges) {
	let mut indices = Vec::new();
	let full = append_level(&mut indices, quads, None);
	let mut holed = [full; 9];
	for (slot, range) in holed.iter_mut().enumerate() {
		let offset = [slot as i32 % 3 - 1, slot as i32 / 3 - 1];
		*range = append_level(&mut indices, quads, Some(offset));
	}
	(indices, IndexRanges { full, holed })
}

/// Appends the quads of one level outside the hole at `hole` (offset from M/4 quads).
fn append_level(indices: &mut Vec<u32>, quads: u32, hole: Option<[i32; 2]>) -> IndexRange {
	let first = indices.len() as u32;
	let row = quads + 1;
	let quarter = (quads / 4) as i32;
	let hole = hole.map(|[x, z]| [(quarter + x) as u32, (quarter + z) as u32]);
	let covered = |x: u32, z: u32| {
		hole.is_some_and(|[hx, hz]| x >= hx && x < hx + quads / 2 && z >= hz && z < hz + quads / 2)
	};
	for band in (0..quads).step_by(BAND as usize) {
		for x in 0..quads {
			for z in band..(band + BAND).min(quads) {
				if covered(x, z) {
					continue;
				}
				let point = |dx: u32, dz: u32| (z + dz) * row + x + dx;
				indices.extend_from_slice(&[point(0, 0), point(0, 1), point(1, 0), point(1, 0), point(0, 1), point(1, 1)]);
			}
		}
	}
	IndexRange { first, count: indices.len() as u32 - first }
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn holes_leave_out_a_quarter_of_the_quads() {
		let quads = 16;
		let (indices, ranges) = build_indices(quads);
		assert_eq!(ranges.of(None).count, quads * quads * 6);
		for z in -1..=1 {
			for x in -1..=1 {
				assert_eq!(ranges.of(Some([x, z])).count, (quads * quads - quads * quads / 4) * 6);
			}
		}
		let last = ranges.of(Some([1, 1]));
		assert_eq!((last.first + last.count) as usize, indices.len());
		assert!(indices.iter().all(|&i| i < (quads + 1) * (quads + 1)));
	}

	#[test]
	fn the_hole_follows_its_offset() {
		let quads = 16;
		let (indices, ranges) = build_indices(quads);
		let row = quads + 1;
		let range = ranges.of(Some([-1, 1]));
		let quads_drawn: Vec<(u32, u32)> = indices[range.first as usize..(range.first + range.count) as usize]
			.chunks_exact(6)
			.map(|quad| (quad[0] % row, quad[0] / row))
			.collect();
		// The hole spans x 3..11 and z 5..13.
		assert!(!quads_drawn.contains(&(3, 5)));
		assert!(!quads_drawn.contains(&(10, 12)));
		assert!(quads_drawn.contains(&(2, 5)));
		assert!(quads_drawn.contains(&(11, 12)));
		assert!(quads_drawn.contains(&(3, 4)));
	}
}
