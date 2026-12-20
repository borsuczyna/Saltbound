//! Colours of the profiler views (matching the panel's teal accent).

pub const CPU_FRAME: [f32; 4] = [0.93, 0.93, 0.93, 1.0];
pub const CPU_BUSY: [f32; 4] = [0.31, 0.84, 0.77, 1.0];
pub const WAIT: [f32; 4] = [0.55, 0.60, 0.68, 1.0];
pub const GPU_FRAME: [f32; 4] = [0.98, 0.66, 0.26, 1.0];
pub const GRAPH_BACKGROUND: [f32; 4] = [0.02, 0.04, 0.055, 1.0];
pub const GUIDE: [f32; 4] = [0.85, 0.35, 0.30, 0.55];
pub const GUIDE_TEXT: [f32; 4] = [0.75, 0.80, 0.82, 0.75];
pub const HEADING: [f32; 4] = [0.49, 0.92, 0.84, 1.0];
pub const BAR_TEXT: [f32; 4] = [0.02, 0.03, 0.04, 1.0];

/// A stable, readable colour per scope name.
pub fn of_name(name: &str) -> [f32; 4] {
	let hash = name.bytes().fold(2166136261u32, |hash, byte| (hash ^ byte as u32).wrapping_mul(16777619));
	let hue = (hash % 360) as f32 / 360.0;
	let [r, g, b] = hsv(hue, 0.45, 0.88);
	[r, g, b, 1.0]
}

fn hsv(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
	let sector = hue * 6.0;
	let fraction = sector.fract();
	let low = value * (1.0 - saturation);
	let falling = value * (1.0 - saturation * fraction);
	let rising = value * (1.0 - saturation * (1.0 - fraction));
	match sector as u32 % 6 {
		0 => [value, rising, low],
		1 => [falling, value, low],
		2 => [low, value, rising],
		3 => [low, falling, value],
		4 => [rising, low, value],
		_ => [value, low, falling],
	}
}

/// Colour of a percentage of the frame: grey when small, then amber, then red.
pub fn of_share(percent: f32) -> [f32; 4] {
	if percent >= 20.0 {
		[1.0, 0.45, 0.38, 1.0]
	} else if percent >= 5.0 {
		[0.98, 0.78, 0.36, 1.0]
	} else {
		[0.78, 0.82, 0.84, 1.0]
	}
}
