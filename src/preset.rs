//! Deterministic camera / sun presets for reproducible comparison screenshots.

/// Camera placement relative to the spawn point on the shore (which faces the open sea).
pub struct Preset {
	pub name: &'static str,
	/// Metres from the spawn point towards the sea (negative = inland).
	pub forward: f32,
	/// Eye height above the sand surface, unless `absolute_y` is set.
	pub eye_height: f32,
	pub absolute_y: Option<f32>,
	pub yaw_degrees: f32,
	pub pitch_degrees: f32,
	pub sun_degrees: f32,
	pub tool: Option<&'static str>,
	/// Frame at which the screenshot is taken (fixed 1/60 s steps).
	pub frames: u32,
}

pub const PRESETS: &[Preset] = &[
	Preset { name: "sunset_shore", forward: 0.0, eye_height: 1.75, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -2.0, sun_degrees: 3.5, tool: None, frames: 300 },
	Preset { name: "midday_shore", forward: 0.0, eye_height: 1.75, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -2.0, sun_degrees: 55.0, tool: None, frames: 300 },
	Preset { name: "dry_close", forward: -10.0, eye_height: 0.25, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -25.0, sun_degrees: 6.0, tool: None, frames: 120 },
	Preset { name: "wet_close", forward: 3.0, eye_height: 0.25, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -20.0, sun_degrees: 4.0, tool: None, frames: 300 },
	Preset { name: "horizon", forward: 0.0, eye_height: 1.75, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: 1.0, sun_degrees: 3.5, tool: None, frames: 300 },
	Preset { name: "low_sand", forward: -6.0, eye_height: 0.2, absolute_y: None, yaw_degrees: 70.0, pitch_degrees: -2.0, sun_degrees: 4.0, tool: None, frames: 120 },
	Preset { name: "excavated", forward: -4.0, eye_height: 1.2, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -35.0, sun_degrees: 5.0, tool: Some("dig"), frames: 360 },
	Preset { name: "wave_in", forward: 1.0, eye_height: 0.6, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -8.0, sun_degrees: 4.0, tool: None, frames: 420 },
	Preset { name: "wave_out", forward: 1.0, eye_height: 0.6, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -8.0, sun_degrees: 4.0, tool: None, frames: 455 },
	// ---- Grab (sand clumps): "grab@START-END" holds the button over that frame range ----
	Preset { name: "grab_cut", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@100-400"), frames: 101 },
	Preset { name: "grab_lift", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@100-400"), frames: 108 },
	Preset { name: "grab_hold", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@60-400"), frames: 170 },
	Preset { name: "grab_side", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 70.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@60-400"), frames: 170 },
	Preset { name: "grab_close", forward: -4.0, eye_height: 1.0, absolute_y: None, yaw_degrees: 30.0, pitch_degrees: -50.0, sun_degrees: 8.0, tool: Some("grab@60-400"), frames: 170 },
	Preset { name: "grab_wet", forward: 1.5, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@60-400"), frames: 170 },
	Preset { name: "grab_drop", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@60-140"), frames: 142 },
	Preset { name: "underwater", forward: 14.0, eye_height: 0.0, absolute_y: Some(-0.6), yaw_degrees: 0.0, pitch_degrees: -10.0, sun_degrees: 8.0, tool: None, frames: 240 },
];

pub fn find(name: &str) -> Option<&'static Preset> {
	PRESETS.iter().find(|preset| preset.name == name)
}
