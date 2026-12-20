//! Command line options (developer / test conveniences).

use crate::config::Quality;

#[derive(Debug, Clone)]
pub struct Args {
	pub quality: Quality,
	pub seed: u32,
	pub validation: bool,
	/// Save a screenshot (PNG) after `screenshot_frame` frames, then exit.
	pub screenshot: Option<String>,
	pub screenshot_frame: Option<u32>,
	/// With `--screenshot`: keep capturing every `sequence_interval` frames, `sequence_count` images in total.
	pub sequence_interval: u32,
	pub sequence_count: u32,
	/// Named camera / sun preset (see `preset.rs`).
	pub preset: Option<String>,
	/// Render every preset in ONE run into this directory (<preset>.png), then exit.
	pub shoot_all: Option<String>,
	pub camera_position: Option<[f32; 3]>,
	pub camera_yaw_pitch: Option<[f32; 2]>,
	pub sun_elevation_deg: Option<f32>,
	pub exposure: Option<f32>,
	pub fly: bool,
	pub global_illumination: bool,
	pub screen_ao: bool,
	pub glossy_rays: bool,
	pub rock: bool,
	/// Scripted tool use for tests: "dig", "deposit" held from frame 5 on.
	pub script_tool: Option<String>,
	pub debug_mode: u32,
}

impl Args {
	pub fn parse() -> Self {
		let mut args = Args {
			quality: Quality::Medium,
			seed: 7,
			validation: cfg!(debug_assertions),
			screenshot: None,
			screenshot_frame: None,
			sequence_interval: 0,
			sequence_count: 1,
			preset: None,
			shoot_all: None,
			camera_position: None,
			camera_yaw_pitch: None,
			sun_elevation_deg: None,
			exposure: None,
			fly: false,
			global_illumination: true,
			screen_ao: true,
			glossy_rays: false,
			rock: false,
			script_tool: None,
			debug_mode: 0,
		};
		let mut iterator = std::env::args().skip(1);
		while let Some(flag) = iterator.next() {
			let mut value = || iterator.next().unwrap_or_default();
			match flag.as_str() {
				"--quality" => args.quality = Quality::from_name(&value()).unwrap_or(Quality::Medium),
				"--seed" => args.seed = value().parse().unwrap_or(7),
				"--validation" => args.validation = true,
				"--no-validation" => args.validation = false,
				"--screenshot" => args.screenshot = Some(value()),
				"--frames" => args.screenshot_frame = value().parse().ok(),
				"--every" => args.sequence_interval = value().parse().unwrap_or(0),
				"--count" => args.sequence_count = value().parse().unwrap_or(1).max(1),
				"--preset" => args.preset = Some(value()),
				"--shoot-all" => args.shoot_all = Some(value()),
				"--pos" => args.camera_position = Some(parse_floats::<3>(&value())),
				"--look" => args.camera_yaw_pitch = Some(parse_floats::<2>(&value())),
				"--sun" => args.sun_elevation_deg = value().parse().ok(),
				"--exposure" => args.exposure = value().parse().ok(),
				"--rtgi" | "--gi" => args.global_illumination = true,
				"--no-gi" => args.global_illumination = false,
				"--no-ssao" => args.screen_ao = false,
				"--path-trace" => {
					args.global_illumination = true;
					args.glossy_rays = true;
				}
				"--rock" => args.rock = true,
				"--fly" => args.fly = true,
				"--tool" => args.script_tool = Some(value()),
				// ---- A5 ----
				"--no-taa" => {}
				"--debug" => args.debug_mode = value().parse().unwrap_or(0),
				other => eprintln!("unknown argument: {other}"),
			}
		}
		args
	}
}

/// Parses "a,b,c" into floats (missing entries become 0).
fn parse_floats<const COUNT: usize>(text: &str) -> [f32; COUNT] {
	let mut values = [0.0; COUNT];
	for (slot, part) in values.iter_mut().zip(text.split(',')) {
		*slot = part.trim().parse().unwrap_or(0.0);
	}
	values
}
