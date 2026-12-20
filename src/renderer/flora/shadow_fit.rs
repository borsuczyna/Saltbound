//! Projection of the sun shadow map: one orthographic square along the sun, fitted around the
//! camera and pushed a third of its size along the view, so most of it lies in front. The centre
//! moves in steps of whole texels in the light's own plane, and the sun direction is quantised, so
//! the projection stays put for many frames and texels never swim. The plants and the rocks snap
//! differently (`PLANT_SNAPPING`, rock_shadow.rs): the rock layers are only redrawn when theirs
//! changes.

use glam::{Mat4, Vec3};

/// Height (m) up to which casters must stay in the map, and the margin beyond the depth needed.
const CASTER_HEIGHT: f32 = 16.0;
const DEPTH_MARGIN: f32 = 12.0;
/// Below this sine of the sun's elevation the depth range stops growing.
const MIN_SUN_SINE: f32 = 0.1;
/// The centre moves along the sun in steps of this many metres.
const DEPTH_SNAP: f32 = 8.0;

/// How coarsely a projection follows the camera and the sun.
#[derive(Clone, Copy, Debug)]
pub struct FitSnapping {
	/// The centre moves by this many texels at a time.
	pub texels: f32,
	/// Steps of the quantised sun direction per unit.
	pub sun_steps: f32,
}

/// The plant layer, redrawn every frame: fine steps.
pub const PLANT_SNAPPING: FitSnapping = FitSnapping { texels: 64.0, sun_steps: 1024.0 };

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ShadowFit {
	pub view_proj: Mat4,
	pub half_extent: f32,
	pub texel: f32,
	/// Changes whenever the projection does.
	pub key: [i32; 6],
}

fn light_up(sun: Vec3) -> Vec3 {
	if sun.y.abs() > 0.99 {
		Vec3::Z
	} else {
		Vec3::Y
	}
}

pub fn fit_shadow(camera: Vec3, forward: Vec3, sun: Vec3, extent: f32, resolution: u32, snapping: FitSnapping) -> ShadowFit {
	let steps = (sun * snapping.sun_steps).round();
	let sun = (steps / snapping.sun_steps).normalize_or(Vec3::Y);
	let half_extent = 0.5 * extent;
	let texel = extent / resolution as f32;
	let flat = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
	let wanted = camera + flat * (extent * 0.3) - Vec3::Y * 2.0;

	// Snap the centre in the plane of the light.
	let rotation = Mat4::look_at_rh(Vec3::ZERO, -sun, light_up(sun));
	let light = rotation.transform_point3(wanted);
	let snap = texel * snapping.texels;
	let cell = ((light.x / snap).round() as i32, (light.y / snap).round() as i32);
	let depth_cell = (light.z / DEPTH_SNAP).round() as i32;
	let snapped = Vec3::new(cell.0 as f32 * snap, cell.1 as f32 * snap, depth_cell as f32 * DEPTH_SNAP);
	let centre = rotation.inverse().transform_point3(snapped);

	// A caster high above a receiver lies far towards the sun when the sun is low: the eye stands
	// back far enough for the tallest palm over the edge of the map.
	let reach = half_extent + CASTER_HEIGHT / sun.y.max(MIN_SUN_SINE) + DEPTH_MARGIN;
	let eye = centre + sun * reach;
	let view = Mat4::look_at_rh(eye, centre, light_up(sun));
	let projection = Mat4::orthographic_rh(-half_extent, half_extent, -half_extent, half_extent, 0.0, reach + half_extent + DEPTH_MARGIN);
	ShadowFit {
		view_proj: projection * view,
		half_extent,
		texel,
		key: [cell.0, cell.1, depth_cell, steps.x as i32, steps.y as i32, steps.z as i32],
	}
}

/// Planes of a view frustum (Vulkan depth 0..1), xyz inward normal, w offset.
pub fn frustum_planes(view_proj: Mat4) -> [[f32; 4]; 6] {
	let row = |index: usize| view_proj.row(index);
	let planes = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1), row(2), row(3) - row(2)];
	planes.map(|plane| {
		let length = plane.truncate().length().max(1e-6);
		(plane / length).to_array()
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_camera_lies_inside_the_map_and_the_fit_is_stable() {
		let sun = Vec3::new(0.4, 0.5, -0.3).normalize();
		let camera = Vec3::new(3.0, 2.0, -7.0);
		let fit = fit_shadow(camera, Vec3::X, sun, 64.0, 2048, PLANT_SNAPPING);
		let clip = fit.view_proj * camera.extend(1.0);
		assert!(clip.x.abs() < 0.9 && clip.y.abs() < 0.9 && (0.0..1.0).contains(&clip.z));
		let moved = fit_shadow(camera + Vec3::new(0.01, 0.0, 0.0), Vec3::X, sun, 64.0, 2048, PLANT_SNAPPING);
		assert_eq!(fit.key, moved.key);
		// The sun's own direction maps to depth only.
		let along = fit.view_proj * (camera + sun * 5.0).extend(1.0);
		assert!((along.x - clip.x).abs() < 1e-4 && (along.y - clip.y).abs() < 1e-4 && along.z < clip.z);
	}
}
