//! First-person camera matrices.

use glam::{Mat4, Vec3};

pub struct Camera {
	pub position: Vec3,
	pub yaw: f32,
	pub pitch: f32,
	pub fov_y: f32,
	pub near: f32,
	pub far: f32,
}

impl Camera {
	pub fn new() -> Self {
		Self {
			position: Vec3::ZERO,
			yaw: 0.0,
			pitch: 0.0,
			fov_y: 68f32.to_radians(),
			near: 0.05,
			far: 40000.0,
		}
	}

	/// Unit forward vector. Yaw 0 looks along -Z, increasing yaw turns left.
	pub fn forward(&self) -> Vec3 {
		Vec3::new(
			-self.yaw.sin() * self.pitch.cos(),
			self.pitch.sin(),
			-self.yaw.cos() * self.pitch.cos(),
		)
	}

	pub fn right(&self) -> Vec3 {
		Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
	}

	pub fn view_matrix(&self) -> Mat4 {
		Mat4::look_to_rh(self.position, self.forward(), Vec3::Y)
	}

	/// Right-handed projection with depth range 0..1 and Vulkan's flipped Y.
	pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
		let mut projection = Mat4::perspective_rh(self.fov_y, aspect, self.near, self.far);
		projection.y_axis.y *= -1.0;
		projection
	}
}
