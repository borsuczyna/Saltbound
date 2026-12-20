//! Scripted rock scenes for the comparison presets (`preset.rs`): a rock is lifted, carried for a
//! moment and thrown as if by the player, or the camera is framed on a heavy rock resting in its
//! detail-stamped contact. Frames are fixed 1/60 s steps.
//!
//! - `rock_throw`: the movable rock nearest the camera is thrown steeply into the sand (crater).
//! - `rock_roll`: the same rock is thrown low and fast, it skids and rolls (track).
//! - `rock_rest`: the camera is placed beside the nearest heavy rock in the dry sand.

use glam::{Vec2, Vec3};

use crate::game::Game;
use crate::world::rocks::handling::Hand;
use crate::world::rocks::interaction::GrabInput;

pub const THROW_SCRIPT: &str = "rock_throw";
pub const ROLL_SCRIPT: &str = "rock_roll";
pub const REST_SCRIPT: &str = "rock_rest";

/// The camera is framed and the rock lifted on this frame, then carried until the throw.
const TAKE_FRAME: u32 = 20;
const THROW_FRAME: u32 = 40;
/// Throw elevation relative to the camera heading (degrees, negative = downwards).
const THROW_ELEVATION_DEGREES: f32 = -55.0;
const ROLL_ELEVATION_DEGREES: f32 = -8.0;

/// Resting close-up: camera distance beyond the rock's radius, eye height above the sand.
const REST_VIEW_DISTANCE: f32 = 0.85;
const REST_EYE_HEIGHT: f32 = 0.75;

/// Applies the preset's rock script for this frame; may override the grab key.
pub fn drive(game: &mut Game, hand: Hand, grab: &mut GrabInput) {
	let elevation = match game.script_tool.as_deref() {
		Some(THROW_SCRIPT) => THROW_ELEVATION_DEGREES,
		Some(ROLL_SCRIPT) => ROLL_ELEVATION_DEGREES,
		Some(REST_SCRIPT) => {
			if game.frame == 1 {
				frame_resting_rock(game);
			}
			return;
		}
		_ => return,
	};

	*grab = GrabInput { pressed: false, held: game.frame < THROW_FRAME };
	if game.frame == TAKE_FRAME {
		if let Some(instance) = nearest_rock(game, true) {
			game.rock_interaction.script_take(&game.rocks, instance);
		}
	}
	if game.frame == THROW_FRAME {
		let heading = Vec2::new(hand.forward.x, hand.forward.z).normalize_or_zero();
		let (sin, cos) = elevation.to_radians().sin_cos();
		let forward = Vec3::new(heading.x * cos, sin, heading.y * cos);
		game.rock_interaction.script_throw(&game.rocks, Hand { forward, ..hand });
	}
}

/// Nearest rock to the camera that is (or is not) light enough to lift and lies above the sea.
fn nearest_rock(game: &Game, movable: bool) -> Option<usize> {
	let eye = game.camera.position;
	game.rocks
		.instances
		.iter()
		.enumerate()
		.filter(|(_, rock)| rock.movable == movable && game.field.water_surface_at(Vec2::new(rock.center.x, rock.center.z)).is_none())
		.min_by(|(_, a), (_, b)| a.center.distance_squared(eye).total_cmp(&b.center.distance_squared(eye)))
		.map(|(index, _)| index)
}

/// Moves the (flying) camera beside the nearest heavy dry rock, looking down at its foot.
fn frame_resting_rock(game: &mut Game) {
	let Some(instance) = nearest_rock(game, false) else { return };
	let rock = game.rocks.instances[instance];
	let eye = game.camera.position;
	let away = Vec2::new(eye.x - rock.center.x, eye.z - rock.center.z).normalize_or(Vec2::X);
	let ground = Vec2::new(rock.center.x, rock.center.z) + away * (rock.radius + REST_VIEW_DISTANCE);
	let eye = Vec3::new(ground.x, game.field.height_at(ground) + REST_EYE_HEIGHT, ground.y);
	let foot = Vec3::new(rock.center.x, game.field.height_at(Vec2::new(rock.center.x, rock.center.z)), rock.center.z);

	let view = foot - eye;
	game.camera.yaw = (-view.x).atan2(-view.z);
	game.camera.pitch = view.y.atan2(Vec2::new(view.x, view.z).length());
	game.player.feet = eye - (game.player.eye_position() - game.player.feet);
	game.camera.position = eye;
}
