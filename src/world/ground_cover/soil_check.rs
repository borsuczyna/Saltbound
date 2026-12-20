//! A CPU mirror of how the sand grid carries the soil tracer (shaders/common/soil_law.glsl,
//! shaders/common/soil_layers.glsl, shaders/sim/sand_grid/soil_evolve.glsl), on a row of cells: water
//! moves sand between neighbours, each face once, slowed by the soil of the cell it leaves, and the
//! arriving sand mixes into the top layer. Checks that sand is neither made nor lost and the tracer
//! stays a share. Sand laid down by the hands, by grains or by transit mixes in by mass with the soil
//! it carries (`soil_laid`), and digging lays open what lies under the surface (`soil_under`).

const SOIL_LAYER: f64 = 0.02;

fn erodibility(soil: f64) -> f64 {
	1.0 + (0.16 - 1.0) * soil
}

fn soil_mix(own: f64, gain: [f64; 2], their: [f64; 2]) -> f64 {
	let total = gain[0] + gain[1];
	if total <= 0.0 {
		return own;
	}
	(own * SOIL_LAYER + gain[0] * their[0] + gain[1] * their[1]) / (SOIL_LAYER + total)
}

/// soilLaid: `gain` metres with the soil share `their` laid on a surface layer holding `own`.
fn soil_laid(own: f64, gain: f64, their: f64) -> f64 {
	soil_mix(own, [gain.max(0.0), 0.0], [their.clamp(0.0, 1.0), 0.0])
}

/// soilUnder: the layer `dug` metres below the undisturbed surface, under a surface layer holding
/// `own`; `ground` is the soil share of the ground map there (its depth taken as deep enough).
fn soil_under(dug: f64, own: f64, ground: f64) -> f64 {
	if dug <= 0.0 {
		own
	} else {
		ground
	}
}

/// The surface layer after `lost` metres left a cell, as the sand step and the apply pass do.
fn soil_after_loss(soil: f64, lost: f64, dug: f64, ground: f64) -> f64 {
	let t = (lost / SOIL_LAYER).min(1.0);
	soil + (soil_under(dug, soil, ground) - soil) * t
}

/// One step of transport on a row: `load(i)` is the flux from cell i to i + 1 (negative: back).
fn step(height: &mut [f64], soil: &mut [f64], load: impl Fn(usize) -> f64) {
	let n = height.len();
	let faces: Vec<f64> = (0..n - 1)
		.map(|i| {
			let flux = load(i);
			let donor = if flux > 0.0 { i } else { i + 1 };
			flux * erodibility(soil[donor])
		})
		.collect();
	let mut next_height = height.to_vec();
	let mut next_soil = soil.to_vec();
	for k in 0..n {
		let from_left = if k > 0 { faces[k - 1] } else { 0.0 };
		let to_right = if k + 1 < n { faces[k] } else { 0.0 };
		next_height[k] += from_left - to_right;
		let gain = [from_left.max(0.0), (-to_right).max(0.0)];
		let their = [if k > 0 { soil[k - 1] } else { 0.0 }, if k + 1 < n { soil[k + 1] } else { 0.0 }];
		next_soil[k] = soil_mix(soil[k], gain, their);
	}
	height.copy_from_slice(&next_height);
	soil.copy_from_slice(&next_soil);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn soil_moves_with_the_sand_and_none_is_lost() {
		let n = 64;
		let mut height: Vec<f64> = (0..n).map(|i| 1.0 + 0.01 * (i as f64 * 0.7).sin()).collect();
		let mut soil: Vec<f64> = (0..n).map(|i| if i < n / 2 { 1.0 } else { 0.0 }).collect();
		let before: f64 = height.iter().sum();
		for t in 0..2000 {
			let phase = t as f64 * 0.05;
			step(&mut height, &mut soil, |i| 0.0004 * (phase + i as f64 * 0.3).sin());
		}
		let after: f64 = height.iter().sum();
		assert!((after - before).abs() < 1e-9, "sand changed by {}", after - before);
		assert!(soil.iter().all(|s| (0.0..=1.0).contains(s)));
		// Soil crossed the edge and sand reached the soil, but the grove still holds its soil.
		assert!(soil[n / 2 + 1] > 0.0 && soil[n / 2 - 2] < 1.0);
		assert!(soil[2] > 0.9);
	}

	/// Lays `total` metres in pieces of `piece`, as grains or a pour arrive over several frames.
	fn lay(mut soil: f64, total: f64, piece: f64, their: f64) -> f64 {
		let mut laid = 0.0;
		while laid < total {
			soil = soil_laid(soil, piece, their);
			laid += piece;
		}
		soil
	}

	#[test]
	fn dug_soil_dumped_on_the_beach_is_soil() {
		// A scoop of grove soil, 5 cm high, landing in 2 mm pieces on bare beach sand.
		let soil = lay(0.0, 0.05, 0.002, 1.0);
		assert!(soil > 0.9, "the heap shows {soil}");
	}

	#[test]
	fn sand_dumped_on_soil_stays_sand() {
		let soil = lay(1.0, 0.05, 0.002, 0.0);
		assert!(soil < 0.1, "the heap shows {soil}");
	}

	#[test]
	fn mixing_is_by_mass() {
		// As much half-soil sand as the surface layer holds: the share comes half way.
		let soil = soil_laid(0.0, SOIL_LAYER, 0.5);
		assert!((soil - 0.25).abs() < 1e-12);
		// Nothing laid, nothing changes; a thin dusting changes little.
		assert_eq!(soil_laid(0.3, 0.0, 1.0), 0.3);
		assert!(soil_laid(0.0, 0.0005, 1.0) < 0.03);
		// Laying the same share again changes nothing.
		assert!((soil_laid(0.4, 0.01, 0.4) - 0.4).abs() < 1e-12);
	}

	#[test]
	fn a_heap_of_soil_stays_soil_as_it_wears_down() {
		// A heap on the beach (no soil in the ground map), 6 cm above the undisturbed surface.
		let mut soil = lay(0.0, 0.06, 0.002, 1.0);
		let mut height = 0.06;
		// Wash or the spade takes 4 cm: still above the beach, still the heap.
		for _ in 0..20 {
			height -= 0.002;
			soil = soil_after_loss(soil, 0.002, -height, 0.0);
		}
		assert!(soil > 0.9, "the worn heap shows {soil}");
		// Dug a few layers below the beach, the sand under it shows again.
		for _ in 0..50 {
			height -= 0.002;
			soil = soil_after_loss(soil, 0.002, -height, 0.0);
		}
		assert!(soil < 0.1, "below the beach it shows {soil}");
	}

	#[test]
	fn soil_resists_the_water() {
		let mut sand = vec![1.0; 3];
		let mut bare = vec![0.0; 3];
		step(&mut sand, &mut bare, |_| 0.001);
		let mut ground = vec![1.0; 3];
		let mut soil = vec![1.0; 3];
		step(&mut ground, &mut soil, |_| 0.001);
		assert!(1.0 - ground[0] < 0.2 * (1.0 - sand[0]));
	}
}
