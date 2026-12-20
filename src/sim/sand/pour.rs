//! Debug pour: drops a disc of sand shaped like a released clump (35 cm x 8 cm, about 30k
//! particles) so the particle system can be tested and tuned without the clump system.
//! Triggered by the `pour_*` screenshot presets (fixed camera rig and timing) or interactively
//! with the P key (drops above the point under the reticle).

use glam::{Vec2, Vec3};

/// One disc of sand to release as flying particles this frame.
#[derive(Clone, Copy, Debug)]
pub struct SandPour {
	/// Centre of the disc (world).
	pub centre: Vec3,
	pub radius: f32,
	pub thickness: f32,
	pub particle_count: u32,
	pub moisture: f32,
	pub velocity: Vec3,
	/// Random speed of individual particles (m/s); also the outward fraying of the rim.
	pub random_speed: f32,
	/// Soil share of the sand (0 beach sand .. 1 soil); `None`: that of the ground below the centre
	/// (sand thrown out of the ground, `sand_particle_emit.comp`).
	pub soil: Option<f32>,
}

impl SandPour {
	pub const CLUMP_RADIUS: f32 = 0.175;
	pub const CLUMP_THICKNESS: f32 = 0.08;
	pub const CLUMP_PARTICLES: u32 = 30_000;

	/// A dry clump-sized disc whose underside is `drop_height` above `ground`.
	pub fn clump_above(ground: Vec3, drop_height: f32) -> Self {
		Self {
			centre: ground + Vec3::Y * (drop_height + 0.5 * Self::CLUMP_THICKNESS),
			radius: Self::CLUMP_RADIUS,
			thickness: Self::CLUMP_THICKNESS,
			particle_count: Self::CLUMP_PARTICLES,
			moisture: 0.12,
			velocity: Vec3::ZERO,
			random_speed: 0.06,
			soil: Some(0.0),
		}
	}

	pub fn volume(&self) -> f32 {
		std::f32::consts::PI * self.radius * self.radius * self.thickness
	}

	pub fn particle_volume(&self) -> f32 {
		self.volume() / self.particle_count as f32
	}
}

/// What a pour preset drops the sand on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PourTarget {
	OpenSand,
	Rock,
}

/// Camera rig and timing of a pour preset (the preset table in `preset.rs` holds the sun and
/// the screenshot frame).
pub struct PourSetup {
	pub preset: &'static str,
	pub target: PourTarget,
	/// Height of the disc's underside above the surface (m).
	pub drop_height: f32,
	/// Frame at which the disc is released.
	pub release_frame: u32,
	/// Horizontal camera distance from the drop point (m) and eye height above it (m).
	pub camera_distance: f32,
	pub camera_height: f32,
	/// Camera bearing around the drop point, measured from the direction towards the sun.
	pub camera_bearing_degrees: f32,
}

/// Frame of the release in every pour preset (after water spin-up and exposure adaptation).
pub const RELEASE_FRAME: u32 = 240;

pub const POUR_SETUPS: &[PourSetup] = &[
	PourSetup { preset: "pour_sand_fall", target: PourTarget::OpenSand, drop_height: 0.45, release_frame: RELEASE_FRAME, camera_distance: 1.25, camera_height: 0.75, camera_bearing_degrees: 115.0 },
	PourSetup { preset: "pour_sand", target: PourTarget::OpenSand, drop_height: 0.45, release_frame: RELEASE_FRAME, camera_distance: 1.25, camera_height: 0.75, camera_bearing_degrees: 115.0 },
	PourSetup { preset: "pour_rock_early", target: PourTarget::Rock, drop_height: 0.3, release_frame: RELEASE_FRAME, camera_distance: 1.6, camera_height: 1.3, camera_bearing_degrees: 50.0 },
	PourSetup { preset: "pour_rock_flow", target: PourTarget::Rock, drop_height: 0.3, release_frame: RELEASE_FRAME, camera_distance: 1.6, camera_height: 1.3, camera_bearing_degrees: 50.0 },
	PourSetup { preset: "pour_rock_rest", target: PourTarget::Rock, drop_height: 0.3, release_frame: RELEASE_FRAME, camera_distance: 1.6, camera_height: 1.3, camera_bearing_degrees: 50.0 },
];

pub fn setup_for(preset: &str) -> Option<&'static PourSetup> {
	POUR_SETUPS.iter().find(|setup| setup.preset == preset)
}

/// The reference rock is the union of three ellipsoids (must match `ptRock` in
/// shaders/lighting/rock_geometry.glsl and sand_particle_surface.glsl).
const ROCK_PARTS: [(Vec3, Vec3); 3] = [
	(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.91, 0.66, 0.78)),
	(Vec3::new(0.49, -0.10, 0.22), Vec3::new(0.67, 0.49, 0.59)),
	(Vec3::new(-0.31, 0.14, -0.19), Vec3::new(0.60, 0.61, 0.52)),
];

/// Height of the rock's upper surface above a world XZ point, if the rock covers it.
pub fn rock_top(rock_centre: Vec3, point: Vec2) -> Option<f32> {
	ROCK_PARTS
		.iter()
		.filter_map(|(offset, radii)| {
			let centre = rock_centre + *offset;
			let dx = (point.x - centre.x) / radii.x;
			let dz = (point.y - centre.z) / radii.z;
			let inside = 1.0 - dx * dx - dz * dz;
			(inside > 0.0).then(|| centre.y + radii.y * inside.sqrt())
		})
		.reduce(f32::max)
}

/// Camera placement looking at `target` from the rig of a pour preset.
pub struct PourCamera {
	pub eye: Vec3,
	pub yaw: f32,
	pub pitch: f32,
}

pub fn camera_for(setup: &PourSetup, target: Vec3, sun_horizontal: Vec2) -> PourCamera {
	let bearing = setup.camera_bearing_degrees.to_radians();
	let towards_sun = sun_horizontal.normalize_or_zero();
	let direction = Vec2::new(
		towards_sun.x * bearing.cos() - towards_sun.y * bearing.sin(),
		towards_sun.x * bearing.sin() + towards_sun.y * bearing.cos(),
	);
	let eye = target + Vec3::new(direction.x, 0.0, direction.y) * setup.camera_distance + Vec3::Y * setup.camera_height;
	let look = (target - eye).normalize();
	// Camera::forward() = (-sin(yaw) cos(pitch), sin(pitch), -cos(yaw) cos(pitch)).
	PourCamera { eye, yaw: (-look.x).atan2(-look.z), pitch: look.y.asin() }
}

/// Distance inland from the spawn point of the open-sand drop (dry sand).
const OPEN_SAND_INLAND: f32 = 8.0;
/// The rock drop lands this far from the rock centre, on the flank facing the camera (m).
const ROCK_IMPACT_OFFSET: f32 = 0.42;

/// Camera and disc of a pour preset. `spawn` / `seaward` come from the island, `ground` samples
/// the sand height, `rock_centre` is where `Game::shore_rock` puts the reference rock.
pub fn preset_rig(
	setup: &PourSetup,
	spawn: Vec2,
	seaward: Vec2,
	ground: impl Fn(Vec2) -> f32,
	rock_centre: Vec3,
	sun_horizontal: Vec2,
) -> (PourCamera, SandPour) {
	match setup.target {
		PourTarget::OpenSand => {
			let point = spawn - seaward * OPEN_SAND_INLAND;
			let impact = Vec3::new(point.x, ground(point), point.y);
			(camera_for(setup, impact, sun_horizontal), SandPour::clump_above(impact, setup.drop_height))
		}
		PourTarget::Rock => {
			// Camera side of the rock first, then the impact point on that flank.
			let rough = camera_for(setup, rock_centre, sun_horizontal);
			let towards_camera = Vec2::new(rough.eye.x - rock_centre.x, rough.eye.z - rock_centre.z).normalize_or_zero();
			let point = Vec2::new(rock_centre.x, rock_centre.z) + towards_camera * ROCK_IMPACT_OFFSET;
			let top = rock_top(rock_centre, point).unwrap_or(rock_centre.y);
			let impact = Vec3::new(point.x, top, point.y);
			// Frame the flank below the impact so the flow and the heap at the base are visible.
			let focus = impact + Vec3::new(towards_camera.x, 0.0, towards_camera.y) * 0.25 - Vec3::Y * 0.3;
			(camera_for(setup, focus, sun_horizontal), SandPour::clump_above(impact, setup.drop_height))
		}
	}
}
