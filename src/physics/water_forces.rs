// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/waterForces.ts

//! What water does to a body: buoyancy of the part that is really below the surface, the pull of
//! the sloping wave, pressure drag on every face that looks into the current, added mass, and the
//! blow of hitting the surface. Stones are convex hulls, so only the hull branch of swash is ported.

use glam::DVec3;

use super::math::{clamp, smoothstep};
use super::rigid::Rigid;
use super::GRAVITY;

pub const WATER_DENSITY: f64 = 1025.0;
const AIR_DENSITY: f64 = 1.2;
/// Half density times drag coefficient times pi: force = AIR_DRAG * radius^2 * speed^2.
pub const AIR_DRAG: f64 = 0.5 * AIR_DENSITY * 0.47 * std::f64::consts::PI;
/// Pressure coefficients of faces looking into the current and away from it.
const FRONT: f64 = 1.1;
const BACK: f64 = 0.35;
/// Roughness length of the sand bed, metres. The current slows down towards the bed like
/// ln(1 + height / ROUGH): a pebble on the sand feels much less of it than the mean over the depth.
const ROUGH: f64 = 0.0006;

/// Share of the mean current at `height` above the bed in water `depth` deep, 0..1.
pub fn near_bed(height: f64, depth: f64) -> f64 {
	if height <= 0.0 {
		return 0.0;
	}
	let log = ((1.0 + depth.max(0.005) / ROUGH).ln() - 1.0).max(1.0);
	((1.0 + height / ROUGH).ln() / log).min(1.0)
}

/// Adds the corner `a` and, when the edge a-b crosses the surface, the crossing.
fn clip_corner(cut: &mut Vec<DVec3>, a: DVec3, b: DVec3, da: f64, db: f64) {
	if da < 0.0 {
		cut.push(a);
	}
	if (da < 0.0) != (db < 0.0) {
		let t = da / (da - db);
		cut.push(a + (b - a) * t);
	}
}

/// Evaluates everything for the current pose into the body. `time` is the moment the forces are
/// needed for. Returns the submerged volume.
pub fn feel_water(b: &mut Rigid, time: f64) -> f64 {
	b.lift = DVec3::ZERO;
	b.lift_torque = DVec3::ZERO;
	b.drag = DVec3::ZERO;
	b.drag_torque = DVec3::ZERO;
	b.drag_rate = 0.0;
	b.spin_rate = 0.0;
	b.virtual_mass = 0.0;
	b.wetness = 0.0;
	let patch = &b.patch;
	if patch.wet < 0.02 {
		b.submerged = 0.0;
		return 0.0;
	}

	// Water plane in the frame of the body: n.x < d is below the surface.
	let p = b.p;
	let level = patch.surface(p.x, p.z, time);
	let (gx, gz) = (patch.water_x, patch.water_z);
	let gn = 1.0 / (1.0 + gx * gx + gz * gz).sqrt();
	let height = (level - p.y) * gn;
	if height < -b.shape.radius {
		b.submerged = 0.0;
		return 0.0;
	}
	let up = DVec3::new(-gx * gn, gn, -gz * gn);
	let wet = smoothstep(0.05, 0.5, patch.wet);
	b.wetness = wet;

	// Water moves up and down with the surface, fully so at the top of the column.
	let bed = patch.base;
	let share = clamp((p.y - bed) / (level - bed).max(0.05), 0.0, 1.0);
	let flow = DVec3::new(patch.flow_x, patch.water_rise * share, patch.flow_z);

	// Everything in body axes, turned back at the end.
	let rt = b.r.transpose();
	let n = rt * up;
	// The current and the body's own motion apart: near the bed the current is slower, the body is not.
	let current = rt * flow;
	let own = rt * b.v;
	let omega = rt * b.w;
	// Height above the undisturbed sand of a point in body axes: h0 + m . k. Below it the sand shields the body.
	let (bx, bz) = (patch.base_x, patch.base_z);
	let h0 = p.y - bed - bx * (p.x - patch.cx) - bz * (p.z - patch.cz);
	let rows = b.r;
	let upward = DVec3::new(
		rows.row(1).x - bx * rows.row(0).x - bz * rows.row(2).x,
		rows.row(1).y - bx * rows.row(0).y - bz * rows.row(2).y,
		rows.row(1).z - bx * rows.row(0).z - bz * rows.row(2).z,
	);
	let log = ((1.0 + (level - bed).max(0.005) / ROUGH).ln() - 1.0).max(1.0);
	let full = ROUGH * log.exp_m1();
	// Apex on the plane: the lid of the cut body then adds no volume.
	let apex = n * height;
	let mut volume = 0.0;
	let mut centroid = DVec3::ZERO;
	let mut force = DVec3::ZERO;
	let mut moment = DVec3::ZERO;
	let mut cut: Vec<DVec3> = Vec::with_capacity(4);
	let shape = &b.shape;
	for (face, [ia, ib, ic]) in shape.indices.iter().enumerate() {
		let (a, e, c) = (shape.vertices[*ia as usize], shape.vertices[*ib as usize], shape.vertices[*ic as usize]);
		let da = a.dot(n) - height;
		let db = e.dot(n) - height;
		let dc = c.dot(n) - height;
		if da >= 0.0 && db >= 0.0 && dc >= 0.0 {
			continue;
		}
		cut.clear();
		if da < 0.0 && db < 0.0 && dc < 0.0 {
			cut.extend_from_slice(&[a, e, c]);
		} else {
			clip_corner(&mut cut, a, e, da, db);
			clip_corner(&mut cut, e, c, db, dc);
			clip_corner(&mut cut, c, a, dc, da);
		}
		let face_normal = shape.faces[face].0;
		for k in 2..cut.len() {
			let (ta, tb, tc) = (cut[0], cut[k - 1], cut[k]);
			let det = (ta - apex).dot((tb - apex).cross(tc - apex)) / 6.0;
			volume += det;
			centroid += det * (ta + tb + tc + apex);

			// Pressure of the relative current on this wet piece, if it is not in the sand.
			let middle = (ta + tb + tc) / 3.0;
			let above = h0 + middle.dot(upward);
			if above <= 0.0 {
				continue;
			}
			let near = if above >= full { 1.0 } else { (1.0 + above / ROUGH).ln() / log };
			let relative = current * near - own - omega.cross(middle);
			let un = relative.dot(face_normal);
			let area = 0.5 * (tb - ta).cross(tc - ta).length();
			let pressure = 0.5 * WATER_DENSITY * area * un * un.abs() * if un < 0.0 { FRONT } else { BACK };
			let skin = 0.5 * WATER_DENSITY * 0.02 * area * relative.length();
			let piece = face_normal * pressure + relative * skin;
			force += piece;
			moment += middle.cross(piece);
		}
	}
	if volume <= 1e-12 {
		b.submerged = 0.0;
		return 0.0;
	}
	let centre = b.r * (centroid / (4.0 * volume));
	let drag = b.r * force;
	let torque = b.r * moment;

	let volume = volume.min(shape.volume) * wet;
	let part = volume / shape.volume;
	let g = WATER_DENSITY * GRAVITY * volume;
	// Sideways the body also feels the pressure field that accelerates the water itself.
	b.lift = DVec3::new(-1.5 * gx * g, g, -1.5 * gz * g);
	b.lift_torque = centre.cross(b.lift);
	b.virtual_mass = 0.5 * WATER_DENSITY * volume;

	// The current where the body is: at its centre, but not lower than half its size above the bed.
	let mean = shape.mean_radius;
	let near = near_bed((p.y - bed).max(0.5 * mean), level - bed);
	let relative = flow * near - b.v;
	let across = relative.x * relative.x + relative.z * relative.z;
	let mut drag = drag;
	// Fast water over a stone on the bed sucks at the part of it that stands out of the sand.
	if p.y - mean < bed + 0.5 * mean {
		drag.y += 0.5
			* WATER_DENSITY
			* 0.22 * std::f64::consts::PI
			* mean * mean
			* part * clamp((p.y + mean - bed) / (2.0 * mean), 0.0, 1.0)
			* across;
	}
	let u = (across + relative.y * relative.y).sqrt();
	b.drag = drag * wet;
	b.drag_torque = torque * wet;
	let total = b.mass + b.virtual_mass;
	let magnitude = b.drag.length();
	// Derivative of quadratic drag with respect to speed, per mass. Keeps the explicit force from overshooting.
	b.drag_rate = if u > 1e-4 { (2.0 * magnitude) / (u * total) } else { 0.0 };
	let turning = b.drag_torque.length();
	let inertia = 3.0 / (b.inverse.x_axis.x + b.inverse.y_axis.y + b.inverse.z_axis.z);
	b.spin_rate = (2.0 * turning * mean) / (inertia * u.max(b.spin_speed() * mean).max(0.05)) + 1.2 * part;

	// Bodies at the surface lose their bobbing to the waves they make.
	let edge = 4.0 * part * (1.0 - part);
	if edge > 0.001 {
		let spring = WATER_DENSITY * GRAVITY * std::f64::consts::PI * mean * mean * edge;
		let damping = 2.0 * 0.22 * (spring * total).sqrt();
		b.drag.y += damping * relative.y;
		b.drag_rate = b.drag_rate.max(damping / total);
	}
	b.submerged = volume;
	volume
}

/// Drag in air: negligible for stones, but it keeps a thrown one honest.
pub fn feel_air(b: &mut Rigid, wind: DVec3, h: f64) {
	let relative = DVec3::new(wind.x - b.v.x, -b.v.y, wind.z - b.v.z);
	let u = relative.length();
	let bare = 1.0 - b.submerged / b.shape.volume;
	let rate = (AIR_DRAG * b.shape.mean_radius.powi(2) * u * bare) / (b.mass + b.virtual_mass);
	let k = (rate * h) / (1.0 + rate * h);
	b.v += relative * k;
	b.w *= 1.0 / (1.0 + 0.25 * rate * h);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn current_slows_towards_the_bed() {
		assert_eq!(near_bed(0.0, 1.0), 0.0);
		assert!(near_bed(0.01, 1.0) < near_bed(0.1, 1.0));
		assert!((near_bed(2.0, 1.0) - 1.0).abs() < 1e-9);
	}
}
