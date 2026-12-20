//! The sea that the panel sets, as swash's swell: the settings of the Waves tab mapped onto the two
//! swell systems of `longwaves`.

use std::f64::consts::PI;

use super::longwaves::Swell;
use crate::config::SimSettings;
use crate::environment::Environment;

/// What sets the sea this frame.
#[derive(Clone, Copy)]
pub struct SeaInput {
	pub settings: SimSettings,
	/// Degrees the panel turns the swell off its main heading.
	pub swell_angle: f32,
	/// 0 = a clean groundswell, 2 = a confused sea in which the younger swell carries half the energy.
	pub cross_sea: f32,
}

impl SeaInput {
	pub fn new(settings: SimSettings, environment: &Environment) -> Self {
		Self { settings, swell_angle: environment.swell_angle, cross_sea: environment.cross_sea }
	}

	/// The swell of these settings. The panel's amplitude is that of the groundswell's crests over
	/// the mean level, so the significant height is twice it.
	pub fn swell(&self) -> Swell {
		let heading = crate::config::swell_travel_direction() as f64 + (self.swell_angle as f64).to_radians();
		let cross = self.cross_sea.clamp(0.0, 2.0) as f64;
		Swell {
			height: 2.0 * self.settings.swell_amplitude.max(0.0) as f64,
			period: self.settings.swell_period.max(1.0) as f64,
			direction: heading.rem_euclid(2.0 * PI),
			// A cross sea is a younger swell with more of the energy, coming in wider and more spread.
			regular: (0.92 - 0.2 * cross).clamp(0.5, 0.95),
			crossing: PI / 8.0 + cross * PI / 16.0,
			spreading: 25.0 - 6.0 * cross,
			..Swell::default()
		}
	}
}
