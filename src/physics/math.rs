// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/math.ts

//! Small numeric helpers of the body physics. Everything is double precision like swash's
//! Float64Arrays; the solver state lives in glam's `DVec3`, `DQuat` and `DMat3`. Symmetric 3x3
//! matrices (inertia tensors) are plain `DMat3`s.

use glam::{DQuat, DVec3};

pub fn clamp(value: f64, low: f64, high: f64) -> f64 {
	if value < low {
		low
	} else if value > high {
		high
	} else {
		value
	}
}

pub fn mix(a: f64, b: f64, t: f64) -> f64 {
	a + (b - a) * t
}

pub fn smoothstep(edge0: f64, edge1: f64, value: f64) -> f64 {
	let t = clamp((value - edge0) / (edge1 - edge0), 0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// Turns `q` by the angular velocity `w` over `dt`, exactly, and renormalises.
pub fn spin(q: DQuat, w: DVec3, dt: f64) -> DQuat {
	let speed = w.length();
	let half = 0.5 * speed * dt;
	let s = if speed > 1e-9 { half.sin() / speed } else { 0.5 * dt };
	let turn = DQuat::from_xyzw(w.x * s, w.y * s, w.z * s, half.cos());
	(turn * q).normalize()
}

/// Angular velocity that turns `a` into `b` within `dt`.
pub fn spin_between(a: DQuat, b: DQuat, dt: f64) -> DVec3 {
	let mut x = -b.w * a.x + b.x * a.w - b.y * a.z + b.z * a.y;
	let mut y = -b.w * a.y + b.x * a.z + b.y * a.w - b.z * a.x;
	let mut z = -b.w * a.z - b.x * a.y + b.y * a.x + b.z * a.w;
	let w = b.w * a.w + b.x * a.x + b.y * a.y + b.z * a.z;
	let w = if w < 0.0 {
		x = -x;
		y = -y;
		z = -z;
		-w
	} else {
		w
	};
	let s = (x * x + y * y + z * z).sqrt();
	let k = if s > 1e-9 { (2.0 * s.atan2(w)) / (s * dt) } else { 2.0 / dt };
	DVec3::new(x * k, y * k, z * k)
}


#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn spin_between_inverts_spin() {
		let a = DQuat::from_rotation_y(0.3) * DQuat::from_rotation_x(-0.2);
		let w = DVec3::new(0.4, -1.2, 2.0);
		let b = spin(a, w, 0.01);
		let back = spin_between(a, b, 0.01);
		assert!((back - w).length() < 1e-6, "{back:?}");
	}
}
