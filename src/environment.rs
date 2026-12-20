//! Solar clock. The initial bearing and altitude match the requested camera preset.
use glam::{Vec2, Vec3};

#[derive(Clone, Copy)]
pub struct Environment {
	pub hour: f32,
	pub running: bool,
	pub minutes_per_day: f32,
	pub bearing: f32,
	pub sunlight: f32,
	pub moonlight: f32,
	pub sky: f32,
	pub swell_angle: f32,
	pub cross_sea: f32,
	pub bloom: f32,
	pub vignette: f32,
	pub hud: bool,
	pub beach: [f32; 4],
}

impl Environment {
	pub fn new(degrees: f32, horizontal: Vec2) -> Self {
		let elevation = degrees.clamp(-90.0,90.0).to_radians();
		let mut env = Self {
			hour: 6.0,
			running: false,
			minutes_per_day: 30.0,
			bearing: 0.0,
			sunlight: 12.0, moonlight: 1.0, sky: 1.0,
			swell_angle: 0.0, cross_sea: 0.0,
			bloom: 0.05, vignette: 0.15, hud: true,
			beach: [1.0; 4],
		};
		// Invert the tilted orbit on the morning half of the day.
		env.hour = 6.0 + (elevation.sin()/Self::TILT.cos()).clamp(-1.0,1.0).asin().to_degrees()/15.0;
		let d = env.sun();
		env.bearing = (horizontal.y.atan2(horizontal.x)-d.z.atan2(d.x)).to_degrees().rem_euclid(360.0);
		env
	}

	const TILT: f32 = 0.12217305; // seven degrees off zenith
	pub fn advance(&mut self, dt: f32) {
		if self.running {
			self.hour = (self.hour + dt * 24.0/(60.0*self.minutes_per_day)).rem_euclid(24.0);
		}
	}

	pub fn sun(&self) -> Vec3 {
		let (s,c) = ((self.hour-6.0)*std::f32::consts::TAU/24.0).sin_cos();
		let (z,x) = self.bearing.to_radians().sin_cos();
		let lateral = s*Self::TILT.sin();
		Vec3::new(x*c-z*lateral, s*Self::TILT.cos(), z*c+x*lateral)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn orbit() {
		let mut e = Environment::new(10.0,Vec2::Y);
		assert!((e.sun().y.asin().to_degrees()-10.0).abs()<0.001 && e.sun().z>0.98);
		for (hour, altitude) in [(0.0,-83.0),(6.0,0.0),(12.0,83.0),(18.0,0.0)] {
			e.hour = hour;
			assert!((e.sun().y.asin().to_degrees()-altitude).abs()<0.001);
		}
		e.running = true;
		e.hour = 23.0;
		e.advance(150.0);
		assert!((e.hour-1.0).abs()<0.001);
	}
}
