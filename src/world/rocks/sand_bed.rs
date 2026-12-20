//! Bowls and rims in the sand around every rock (film 23 s, 92 s): the sand at the foot of the
//! rock is lowered into a shallow moat and exactly that volume is deposited as a soft rim further
//! out. Stamped once into the initial simulation heightfield before it is uploaded, so the sum of
//! all sand heights is unchanged (to float rounding).

use glam::Vec2;

use super::RockInstance;

/// Moat depth and width as functions of the rock's mean footprint radius (m).
fn bowl_depth(mean_radius: f32) -> f32 {
	(0.025 + 0.035 * mean_radius).clamp(0.025, 0.08)
}

fn bowl_width(mean_radius: f32) -> f32 {
	0.16 + 0.32 * mean_radius
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// Signed distance (m, approximate) from the edge of the rock's footprint ellipse.
fn footprint_edge_distance(rock: &RockInstance, point: Vec2) -> f32 {
	let offset = point - Vec2::new(rock.center.x, rock.center.z);
	let (sin, cos) = rock.yaw.sin_cos();
	// Inverse of the yaw rotation used by the placement.
	let local = Vec2::new(offset.x * cos - offset.y * sin, offset.x * sin + offset.y * cos);
	let semi_axes = Vec2::new(rock.footprint[0], rock.footprint[1]) * 0.9;
	let normalised = (local / semi_axes).length();
	let mean_radius = (semi_axes.x * semi_axes.y).sqrt();
	(normalised - 1.0) * mean_radius
}

/// Lowers and raises `texels` (r = sand height) around every rock, conserving the sand volume.
pub fn stamp_bowls(texels: &mut [[f32; 4]], resolution: usize, domain_size: f32, rocks: &[RockInstance]) {
	let cell = domain_size / resolution as f32;
	let to_cell = |coordinate: f32| ((coordinate + 0.5 * domain_size) / cell - 0.5).round() as i64;

	for rock in rocks {
		let mean_radius = (rock.footprint[0] * rock.footprint[1]).sqrt() * 0.9;
		let depth = bowl_depth(mean_radius);
		let width = bowl_width(mean_radius);
		let rim_centre = 0.8 * width;
		let rim_sigma = 0.35 * width + 0.03;
		let reach = rock.footprint[0].max(rock.footprint[1]) + rim_centre + 3.0 * rim_sigma;

		let lowest = (to_cell(rock.center.x - reach).max(0), to_cell(rock.center.z - reach).max(0));
		let highest = (
			to_cell(rock.center.x + reach).min(resolution as i64 - 1),
			to_cell(rock.center.z + reach).min(resolution as i64 - 1),
		);
		if lowest.0 > highest.0 || lowest.1 > highest.1 {
			continue;
		}

		// Per-texel moat lowering and unit rim profile, then scale the rim to the removed volume.
		let mut lowering = Vec::new();
		let mut rim = Vec::new();
		let mut removed = 0.0f64;
		let mut rim_total = 0.0f64;
		for row in lowest.1..=highest.1 {
			for column in lowest.0..=highest.0 {
				let point = Vec2::new(
					(column as f32 + 0.5) * cell - 0.5 * domain_size,
					(row as f32 + 0.5) * cell - 0.5 * domain_size,
				);
				let edge = footprint_edge_distance(rock, point);
				let lower = depth * smoothstep(-0.5 * width, 0.0, edge) * (1.0 - smoothstep(0.0, width, edge));
				let raise = if edge > 0.0 { (-0.5 * ((edge - rim_centre) / rim_sigma).powi(2)).exp() } else { 0.0 };
				let index = row as usize * resolution + column as usize;
				lowering.push((index, lower));
				rim.push(raise);
				removed += lower as f64;
				rim_total += raise as f64;
			}
		}
		if rim_total <= 0.0 {
			continue;
		}

		let rim_height = (removed / rim_total) as f32;
		for ((index, lower), raise) in lowering.into_iter().zip(rim) {
			texels[index][0] += rim_height * raise - lower;
		}
	}
}
