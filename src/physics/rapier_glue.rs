//! Conversions between the solver state (glam 0.29, double precision) and Rapier's math types
//! (single precision, its own glam). Rapier only ever sees single precision poses and velocities;
//! everything integrated here stays in doubles, as in swash.

use glam::{DQuat, DVec3};
use rapier3d::math::{Pose, Rotation, Vector};

pub fn to_vector(v: DVec3) -> Vector {
	Vector::new(v.x as f32, v.y as f32, v.z as f32)
}

pub fn from_vector(v: Vector) -> DVec3 {
	DVec3::new(v.x as f64, v.y as f64, v.z as f64)
}

pub fn to_rotation(q: DQuat) -> Rotation {
	Rotation::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32).normalize()
}

pub fn from_rotation(q: &Rotation) -> DQuat {
	DQuat::from_xyzw(q.x as f64, q.y as f64, q.z as f64, q.w as f64)
}

pub fn pose(translation: DVec3, rotation: DQuat) -> Pose {
	Pose::from_parts(to_vector(translation), to_rotation(rotation))
}
