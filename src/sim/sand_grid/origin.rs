//! The undisturbed beach (RG32_ORIGIN): height and distance to the mean shoreline, the profile the
//! beach returns to under running water and the reference of the ground water (swash ground.wgsl
//! `bake`, which evaluates the scene; here the island's initial terrain is resampled on the CPU).

/// Texels of the origin image: (undisturbed height, distance to the shoreline, positive inland), on a
/// grid of `cells` per side over the `domain` (m). `terrain`: r = sand height, `resolution` per side.
pub fn origin_texels(terrain: &[[f32; 4]], resolution: usize, cells: usize, domain: f32, sea_level: f32) -> Vec<[f32; 2]> {
	let heights: Vec<f32> = (0..cells * cells)
		.map(|index| {
			let u = ((index % cells) as f32 + 0.5) / cells as f32;
			let v = ((index / cells) as f32 + 0.5) / cells as f32;
			bilinear(terrain, resolution, u, v)
		})
		.collect();
	let land: Vec<bool> = heights.iter().map(|&height| height > sea_level).collect();
	let shore = signed_shore_distance(&land, cells);
	let cell_size = domain / cells as f32;
	heights.iter().zip(&shore).map(|(&height, &distance)| [height, distance * cell_size]).collect()
}

/// Sand height at texture coordinates (u, v), bilinear between cell centres, clamped at the edge.
fn bilinear(terrain: &[[f32; 4]], resolution: usize, u: f32, v: f32) -> f32 {
	let last = resolution as f32 - 1.0;
	let x = (u * resolution as f32 - 0.5).clamp(0.0, last);
	let y = (v * resolution as f32 - 0.5).clamp(0.0, last);
	let (x0, y0) = (x.floor() as usize, y.floor() as usize);
	let (x1, y1) = ((x0 + 1).min(resolution - 1), (y0 + 1).min(resolution - 1));
	let (fx, fy) = (x - x0 as f32, y - y0 as f32);
	let at = |i: usize, j: usize| terrain[j * resolution + i][0];
	let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * fx;
	let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * fx;
	top + (bottom - top) * fy
}

/// Distance in cells from every cell to the shoreline: the boundary between land and sea, half a
/// cell from the centres on either side. Positive on land, negative in the sea. Two-pass chamfer
/// distance (weights 1 and sqrt 2): within a few percent of the Euclidean distance, which is plenty
/// for a profile that only sets where the ground water rests.
fn signed_shore_distance(land: &[bool], cells: usize) -> Vec<f32> {
	let to_sea = chamfer(land, cells, false);
	let to_land = chamfer(land, cells, true);
	land.iter()
		.enumerate()
		.map(|(index, &is_land)| if is_land { to_sea[index] - 0.5 } else { -(to_land[index] - 0.5) })
		.collect()
}

/// Chamfer distance (cells) from every cell to the nearest cell whose class is `target`.
fn chamfer(land: &[bool], cells: usize, target: bool) -> Vec<f32> {
	const FAR: f32 = 1.0e6;
	let diagonal = std::f32::consts::SQRT_2;
	let mut distance: Vec<f32> = land.iter().map(|&is_land| if is_land == target { 0.0 } else { FAR }).collect();
	let n = cells as isize;
	let relax = |distance: &mut Vec<f32>, x: isize, y: isize, neighbours: &[(isize, isize, f32)]| {
		let index = (y * n + x) as usize;
		let mut best = distance[index];
		for &(dx, dy, weight) in neighbours {
			let (i, j) = (x + dx, y + dy);
			if i >= 0 && j >= 0 && i < n && j < n {
				best = best.min(distance[(j * n + i) as usize] + weight);
			}
		}
		distance[index] = best;
	};
	let forward = [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, diagonal), (1, -1, diagonal)];
	let backward = [(1, 0, 1.0), (0, 1, 1.0), (1, 1, diagonal), (-1, 1, diagonal)];
	for y in 0..n {
		for x in 0..n {
			relax(&mut distance, x, y, &forward);
		}
	}
	for y in (0..n).rev() {
		for x in (0..n).rev() {
			relax(&mut distance, x, y, &backward);
		}
	}
	distance
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn straight_shore_is_signed_and_linear() {
		// Land where x >= 32 on a 64 grid: the shoreline lies at x = 32.
		let cells = 64;
		let land: Vec<bool> = (0..cells * cells).map(|index| index % cells >= 32).collect();
		let shore = signed_shore_distance(&land, cells);
		let row = 20 * cells;
		assert!((shore[row + 32] - 0.5).abs() < 1e-5);
		assert!((shore[row + 31] + 0.5).abs() < 1e-5);
		assert!((shore[row + 40] - 8.5).abs() < 1e-5);
		assert!((shore[row + 10] + 21.5).abs() < 1e-5);
	}

	#[test]
	fn resampling_keeps_a_plane() {
		let resolution = 32;
		let terrain: Vec<[f32; 4]> = (0..resolution * resolution)
			.map(|index| [((index % resolution) as f32 + 0.5) / resolution as f32, 0.0, 0.0, 0.0])
			.collect();
		let origin = origin_texels(&terrain, resolution, 16, 160.0, 0.5);
		// Interior texels follow the plane height = u exactly; the sign flips across u = 0.5.
		let u = |i: usize| (i as f32 + 0.5) / 16.0;
		for i in 2..14 {
			assert!((origin[5 * 16 + i][0] - u(i)).abs() < 1e-5);
			assert_eq!(origin[5 * 16 + i][1] > 0.0, u(i) > 0.5);
		}
	}
}
