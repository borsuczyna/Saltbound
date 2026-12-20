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
	Preset { name: "dry_pit", forward: -14.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 20.0, pitch_degrees: -38.0, sun_degrees: 28.0, tool: Some("dig"), frames: 420 },
	// Water review: breakers and bores from a raised viewpoint, and the swash zone seen from above.
	Preset { name: "surf_zone", forward: 3.0, eye_height: 2.2, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -9.0, sun_degrees: 28.0, tool: None, frames: 420 },
	Preset { name: "swash_top", forward: 5.0, eye_height: 1.6, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -38.0, sun_degrees: 32.0, tool: None, frames: 420 },
	// ---- Grab (sand clumps): "grab@START-END" holds the button over that frame range ----
	Preset { name: "grab_cut", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@100-400"), frames: 101 },
	Preset { name: "grab_lift", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@100-400"), frames: 108 },
	Preset { name: "grab_hold", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@60-400"), frames: 170 },
	Preset { name: "grab_side", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 70.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@60-400"), frames: 170 },
	Preset { name: "grab_close", forward: -4.0, eye_height: 1.0, absolute_y: None, yaw_degrees: 30.0, pitch_degrees: -50.0, sun_degrees: 8.0, tool: Some("grab@60-400"), frames: 170 },
	Preset { name: "grab_wet", forward: 1.5, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@60-400"), frames: 170 },
	Preset { name: "grab_drop", forward: -4.0, eye_height: 1.4, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 8.0, tool: Some("grab@60-140"), frames: 142 },
	Preset { name: "grab_drop_land", forward: -4.0, eye_height: 1.0, absolute_y: None, yaw_degrees: 30.0, pitch_degrees: -50.0, sun_degrees: 8.0, tool: Some("grab@60-140"), frames: 158 },
	Preset { name: "grab_drop_settle", forward: -4.0, eye_height: 1.0, absolute_y: None, yaw_degrees: 30.0, pitch_degrees: -50.0, sun_degrees: 8.0, tool: Some("grab@60-140"), frames: 230 },
	Preset { name: "underwater", forward: 14.0, eye_height: 0.0, absolute_y: Some(-0.6), yaw_degrees: 0.0, pitch_degrees: -10.0, sun_degrees: 8.0, tool: None, frames: 240 },
	// ---- Sand detail close-ups (scripted walker / tool demo, see sand_script.rs) ----
	Preset { name: "footprints_close", forward: -8.0, eye_height: 0.9, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -40.0, sun_degrees: 7.0, tool: Some("walk"), frames: 240 },
	Preset { name: "footprints_damp", forward: -1.5, eye_height: 0.9, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -40.0, sun_degrees: 7.0, tool: Some("walk"), frames: 240 },
	Preset { name: "tools_close", forward: -6.0, eye_height: 1.5, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -50.0, sun_degrees: 8.0, tool: Some("tools_demo"), frames: 220 },
	// ---- Sand particles: a clump-sized disc of sand dropped at frame 240 (camera rig and drop in
	// src/sim/sand/pour.rs; the camera fields here are replaced by the rig). Impact after ~16 frames.
	Preset { name: "pour_sand_fall", forward: 0.0, eye_height: 1.75, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: 0.0, sun_degrees: 9.0, tool: None, frames: 250 },
	Preset { name: "pour_sand", forward: 0.0, eye_height: 1.75, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: 0.0, sun_degrees: 9.0, tool: None, frames: 290 },
	Preset { name: "pour_rock_early", forward: 0.0, eye_height: 1.75, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: 0.0, sun_degrees: 30.0, tool: None, frames: 265 },
	Preset { name: "pour_rock_flow", forward: 0.0, eye_height: 1.75, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: 0.0, sun_degrees: 30.0, tool: None, frames: 285 },
	Preset { name: "pour_rock_rest", forward: 0.0, eye_height: 1.75, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: 0.0, sun_degrees: 30.0, tool: None, frames: 375 },
	// ---- /Sand particles ----
	// ---- Audio scenarios ---- (camera of "trench_flow" / "pit_pour" is placed by src/excavation.rs)
	Preset { name: "calm_water", forward: 1.0, eye_height: 0.6, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -8.0, sun_degrees: 6.0, tool: None, frames: 300 },
	Preset { name: "trench_flow", forward: 0.0, eye_height: 1.6, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 30.0, tool: Some("trench"), frames: 900 },
	Preset { name: "pit_pour", forward: 0.0, eye_height: 1.6, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -30.0, sun_degrees: 30.0, tool: Some("pour"), frames: 720 },
	// Rocks (film 1 s, 104 s, 33 s; see B:/Saltbound_work/film/rocks/REPORT.md).
	Preset { name: "rocks_sunset_shore", forward: 3.0, eye_height: 1.6, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -9.0, sun_degrees: 3.5, tool: None, frames: 300 },
	Preset { name: "rock_closeup", forward: 9.9, eye_height: 0.95, absolute_y: None, yaw_degrees: 180.0, pitch_degrees: -30.0, sun_degrees: 7.0, tool: None, frames: 300 },
	Preset { name: "rocks_swash", forward: 6.6, eye_height: 1.3, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -32.0, sun_degrees: 6.0, tool: None, frames: 420 },
	Preset { name: "wet_rock", forward: 9.9, eye_height: 0.95, absolute_y: None, yaw_degrees: 180.0, pitch_degrees: -30.0, sun_degrees: 7.0, tool: None, frames: 600 },
	// ---- Rock handling (src/rock_script.rs): lifted at frame 20, thrown at 40 / camera framed on a rock ----
	Preset { name: "rock_throw_crater", forward: -6.0, eye_height: 1.5, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -42.0, sun_degrees: 9.0, tool: Some("rock_throw"), frames: 150 },
	Preset { name: "rock_roll_track", forward: -8.0, eye_height: 1.6, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -22.0, sun_degrees: 9.0, tool: Some("rock_roll"), frames: 240 },
	Preset { name: "rock_contact_rest", forward: -4.0, eye_height: 1.0, absolute_y: None, yaw_degrees: 0.0, pitch_degrees: -35.0, sun_degrees: 9.0, tool: Some("rock_rest"), frames: 60 },
];

pub fn find(name: &str) -> Option<&'static Preset> {
	PRESETS.iter().find(|preset| preset.name == name)
}

// ---- Audio scenarios ----
/// Wave climate a preset needs instead of the default swell.
#[derive(Clone, Copy)]
pub struct SeaState {
	pub swell_amplitude: f32,
	pub swell_period: f32,
	pub cross_sea: f32,
}

/// The panel's "Calm" wave preset.
pub const CALM_SEA: SeaState = SeaState { swell_amplitude: 0.06, swell_period: 6.0, cross_sea: 0.2 };

/// Calm water for the lapping scenario.
pub fn sea_state(name: &str) -> Option<SeaState> {
	(name == "calm_water").then_some(CALM_SEA)
}

/// Swell amplitude (m) a scenario imposes at `seconds` of game time, if it changes the sea while
/// running. "trench_flow" keeps the default swell for 24 s (the uprush feeds the dug channel),
/// then calms it over 6 s so the channel drains and falls silent.
pub fn scheduled_swell(name: &str, seconds: f32, default_amplitude: f32) -> Option<f32> {
	if name != "trench_flow" {
		return None;
	}
	let calm = 0.02;
	let fade = ((seconds - 24.0) / 6.0).clamp(0.0, 1.0);
	Some(default_amplitude + (calm - default_amplitude) * fade)
}
