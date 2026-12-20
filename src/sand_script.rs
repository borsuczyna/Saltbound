//! Scripted sand interactions for the close-up comparison presets (`preset.rs`): a virtual walker
//! that leaves a trail of footprints in front of the (flying) preset camera, and a short tool demo
//! (dig, deposit, push) next to the camera's aim point. Frames are fixed 1/60 s steps.

use glam::{Vec2, Vec3};

use crate::game::Game;
use crate::sim::tools::{deposit_profile_integral, ToolCommand, ToolMode};

/// Script names (`Preset::tool` / `--script-tool`).
pub const WALK_SCRIPT: &str = "walk";
pub const TOOLS_DEMO_SCRIPT: &str = "tools_demo";

const SCRIPT_START_FRAME: u32 = 6;
const WALK_SPEED: f32 = 1.3;
const WALK_FRAMES: u32 = 170;
/// Walker start relative to the camera: metres ahead and to the right of it.
const WALK_START_AHEAD: f32 = 0.2;
const WALK_START_RIGHT: f32 = -0.3;
/// Walking direction relative to the camera heading (radians, positive towards the right).
const WALK_HEADING: f32 = 0.12;

const DEMO_DIG_FRAMES: (u32, u32) = (6, 20);
const DEMO_DEPOSIT_FRAMES: (u32, u32) = (30, 70);
const DEMO_PUSH_FRAMES: (u32, u32) = (80, 150);
const DEMO_SIDE_OFFSET: f32 = 0.85;
const DEMO_PUSH_SPEED: f32 = 0.55;
const DEMO_DEPOSIT_RATE: f32 = 0.06;

fn camera_ground_frame(game: &Game) -> (Vec2, Vec2, Vec2) {
	let position = game.camera.position;
	let forward = game.camera.forward();
	let forward = Vec2::new(forward.x, forward.z).normalize_or_zero();
	let right = Vec2::new(-forward.y, forward.x);
	(Vec2::new(position.x, position.z), forward, right)
}

/// Feet of the scripted walker and whether it is walking this frame.
pub fn scripted_walker(game: &Game) -> (Vec3, bool) {
	let (camera, forward, right) = camera_ground_frame(game);
	let heading = Vec2::from_angle(WALK_HEADING).rotate(forward);
	let start = camera + forward * WALK_START_AHEAD + right * WALK_START_RIGHT;
	let walked_frames = game.frame.saturating_sub(SCRIPT_START_FRAME).min(WALK_FRAMES);
	let position = start + heading * (WALK_SPEED * walked_frames as f32 / 60.0);
	let walking = game.frame > SCRIPT_START_FRAME && game.frame <= SCRIPT_START_FRAME + WALK_FRAMES;
	(Vec3::new(position.x, game.field.height_at(position), position.y), walking)
}

fn within(frame: u32, range: (u32, u32)) -> bool {
	frame >= range.0 && frame < range.1
}

/// Tool command of the tools demo for this frame, if the demo is running.
pub fn scripted_tool_demo(game: &mut Game, dt: f32) -> Option<ToolCommand> {
	if game.script_tool.as_deref() != Some(TOOLS_DEMO_SCRIPT) {
		return None;
	}
	let hit = game.raycast_sand()?;
	let aim = Vec2::new(hit.x, hit.z);
	let (_, forward, right) = camera_ground_frame(game);
	let step = dt.min(1.0 / 30.0);
	let frame = game.frame;

	if within(frame, DEMO_DIG_FRAMES) {
		return Some(ToolCommand { mode: ToolMode::Dig, center: aim, radius: 0.28, amount: 1.6 * step, direction: Vec2::ZERO, ..ToolCommand::NONE });
	}
	if within(frame, DEMO_DEPOSIT_FRAMES) && game.inventory.carried_volume > 1.0e-4 {
		let radius = 0.32;
		let handful = game.inventory.take(DEMO_DEPOSIT_RATE * step);
		let peak = (handful.volume / deposit_profile_integral(radius)).min(0.08);
		let center = aim + right * DEMO_SIDE_OFFSET;
		let soil = handful.soil;
		return Some(ToolCommand { mode: ToolMode::Deposit, center, radius, amount: peak, direction: Vec2::ZERO, soil, ..ToolCommand::NONE });
	}
	if within(frame, DEMO_PUSH_FRAMES) {
		let travelled = (frame - DEMO_PUSH_FRAMES.0) as f32 / 60.0 * DEMO_PUSH_SPEED;
		let center = aim - right * DEMO_SIDE_OFFSET - forward * 0.3 + forward * travelled;
		return Some(ToolCommand { mode: ToolMode::Push, center, radius: 0.22, amount: 0.15 * step, direction: forward, ..ToolCommand::NONE });
	}
	None
}
