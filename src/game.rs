//! Game state: player, tools, sun and per-frame update logic.

use glam::{Vec2, Vec3};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::camera::Camera;
use crate::cli::Args;
use crate::input::Input;
use crate::player::Player;
use crate::renderer::{Feedback, FrameInput};
use crate::sim::tools::{deposit_profile_integral, Inventory, ToolCommand, ToolMode};
use crate::world::heightfield::HeightField;
use crate::world::island::Island;

const MIN_RADIUS: f32 = 0.25;
const MAX_RADIUS: f32 = 3.0;
const REACH: f32 = 14.0;
const CARRY_CAPACITY: f32 = 3.0;
/// Sand volume handed over per second while depositing (m^3/s).
const DEPOSIT_VOLUME_RATE: f32 = 0.06;

pub struct Game {
	pub camera: Camera,
	pub player: Player,
	pub field: HeightField,
	pub inventory: Inventory,
	pub brush_radius: f32,
	left_action: Option<ToolMode>,
	pub sun_elevation: f32,
	pub sun_azimuth_direction: Vec2,
	pub exposure: f32,
	fixed_exposure: bool,
	pub debug_mode: u32,
	pub path_trace: bool,
	pub glossy_rays: bool,
	pub rock: bool,
	pub rock_position: Vec3,
	pub show_stats: bool,
	pub time: f32,
	pub script_tool: Option<String>,
	pub frame: u32,
	domain_size: f32,
}

impl Game {
	pub fn new(island: &Island, field: HeightField, args: &Args) -> Self {
		let (spawn, seaward) = island.find_spawn();
		let mut camera = Camera::new();
		camera.yaw = (-seaward.x).atan2(-seaward.y);
		camera.pitch = -0.03;
		let ground = field.height_at(spawn);
		let mut player = Player::new(Vec3::new(spawn.x, ground, spawn.y));
		player.fly_mode = args.fly;

		if let Some(position) = args.camera_position {
			player.feet = Vec3::new(position[0], position[1] - 1.75, position[2]);
		}
		if let Some(angles) = args.camera_yaw_pitch {
			camera.yaw = angles[0].to_radians();
			camera.pitch = angles[1].to_radians();
		}
		let mut script_tool = args.script_tool.clone();
		let mut preset_sun = None;
		if let Some(preset) = args.preset.as_deref().and_then(crate::preset::find) {
			let position = spawn + seaward * preset.forward;
			let ground = field.height_at(position);
			let eye_y = preset.absolute_y.unwrap_or(ground + preset.eye_height);
			// Fly mode keeps the camera exactly where the preset puts it.
			player.fly_mode = true;
			player.feet = Vec3::new(position.x, eye_y - 1.75, position.y);
			camera.yaw += preset.yaw_degrees.to_radians();
			camera.pitch = preset.pitch_degrees.to_radians();
			preset_sun = Some(preset.sun_degrees);
			script_tool = preset.tool.map(str::to_string).or(script_tool);
		}
		let sun_degrees = args.sun_elevation_deg.or(preset_sun).unwrap_or(10.0);
		// Sun sits ahead of the player, slightly to the side, over the sea.
		let rotation = 0.45f32;
		let sun_direction = Vec2::new(
			seaward.x * rotation.cos() - seaward.y * rotation.sin(),
			seaward.x * rotation.sin() + seaward.y * rotation.cos(),
		);
		Self {
			camera,
			player,
			field,
			inventory: Inventory::new(CARRY_CAPACITY),
			brush_radius: 0.7,
			left_action: None,
			sun_elevation: sun_degrees.to_radians(),
			sun_azimuth_direction: sun_direction,
			exposure: args.exposure.unwrap_or(0.35),
			fixed_exposure: args.exposure.is_some(),
			debug_mode: args.debug_mode,
			path_trace: args.path_trace,
			glossy_rays: args.glossy_rays,
			rock: args.rock,
			rock_position: Self::shore_rock(island),
			show_stats: true,
			time: 0.0,
			script_tool,
			frame: 0,
			domain_size: 160.0,
		}
	}

	/// Place the optional lighting reference at the first waterline beyond spawn.
	pub fn shore_rock(island: &Island) -> Vec3 {
		let (spawn, direction) = island.find_spawn();
		let mut p = spawn + Vec2::new(-direction.y, direction.x) * 0.8;
		for _ in 0..64 {
			if island.height(p) <= 0.0 {
				break;
			}
			p += direction * 0.25;
		}
		Vec3::new(p.x, island.height(p) + 0.16, p.y)
	}

	pub fn sun_direction(&self) -> Vec3 {
		let horizontal = self.sun_elevation.cos();
		Vec3::new(
			self.sun_azimuth_direction.x * horizontal,
			self.sun_elevation.sin(),
			self.sun_azimuth_direction.y * horizontal,
		)
		.normalize()
	}

	/// Applies feedback from the GPU (sand removed, CPU terrain mirror, exposure).
	pub fn apply_feedback(&mut self, feedback: &Feedback) {
		self.inventory.add(feedback.removed_volume);
		if let Some(window) = &feedback.window {
			self.field.update_window(
				window.origin,
				crate::renderer::WINDOW_SIZE,
				&window.terrain,
				&window.water,
			);
		}
		if let (Some(log_luminance), false) = (feedback.average_log_luminance, self.fixed_exposure) {
			let target = (0.32 / log_luminance.exp().max(1.0e-4)).clamp(0.03, 4.0);
			// Fast adaptation right after start so fixed-frame screenshots are converged and deterministic.
			let adaptation = if self.frame < 90 { 0.15 } else { 0.03 };
			self.exposure += (target - self.exposure) * adaptation;
		}
	}

	pub fn update(&mut self, input: &Input, dt: f32, mouse_captured: bool) {
		self.time += dt;
		self.frame += 1;
		if mouse_captured {
			let sensitivity = 0.0022;
			self.camera.yaw -= input.mouse_delta.x * sensitivity;
			self.camera.pitch = (self.camera.pitch - input.mouse_delta.y * sensitivity).clamp(-1.55, 1.55);
			self.brush_radius = (self.brush_radius * (1.0 + input.wheel * 0.12)).clamp(MIN_RADIUS, MAX_RADIUS);
		}

		if input.just_pressed(KeyCode::KeyF) {
			self.player.fly_mode = !self.player.fly_mode;
		}
		if input.held(KeyCode::KeyT) {
			self.sun_elevation = (self.sun_elevation + dt * 0.15).min(1.45);
		}
		if input.held(KeyCode::KeyY) {
			self.sun_elevation = (self.sun_elevation - dt * 0.15).max(-0.1);
		}
		if input.just_pressed(KeyCode::F2) {
			self.debug_mode = (self.debug_mode + 1) % 6;
		}
		if input.just_pressed(KeyCode::F6) {
			self.path_trace = !self.path_trace;
		}
		if input.just_pressed(KeyCode::F7) {
			self.rock = !self.rock;
		}
		if input.just_pressed(KeyCode::F3) {
			self.show_stats = !self.show_stats;
		}

		self.player.update(input, &self.camera, &self.field, dt);
		self.camera.position = self.player.eye_position();
	}

	/// Marches a ray against the sand surface (ignores water).
	pub fn raycast_sand(&self) -> Option<Vec3> {
		let origin = self.camera.position;
		let direction = self.camera.forward();
		let height_above = |point: Vec3| point.y - self.field.height_at(Vec2::new(point.x, point.z));
		let mut previous_distance = 0.0;
		let mut distance = 0.05;
		while distance < REACH {
			if height_above(origin + direction * distance) <= 0.0 {
				let (mut near, mut far) = (previous_distance, distance);
				for _ in 0..8 {
					let middle = 0.5 * (near + far);
					if height_above(origin + direction * middle) <= 0.0 {
						far = middle;
					} else {
						near = middle;
					}
				}
				return Some(origin + direction * far);
			}
			previous_distance = distance;
			distance += 0.04 + distance * 0.01;
		}
		None
	}

	fn build_tool(&mut self, input: &Input, dt: f32, mouse_captured: bool) -> ToolCommand {
		let scripted = |name: &str| {
			self.script_tool.as_deref() == Some(name) && self.frame > 5
		};
		let left = mouse_captured && input.mouse_held(MouseButton::Left);
		// Choose once per press. Sprinting while carrying must not drop the scoop.
		if !left {
			self.left_action = None;
		} else if self.left_action.is_none() {
			let shift = input.held(KeyCode::ShiftLeft) || input.held(KeyCode::ShiftRight);
			self.left_action = Some(if shift { ToolMode::Dig } else { ToolMode::Grab });
		}
		let scripted_grab = scripted("grab") && self.frame < 120;
		if self.left_action == Some(ToolMode::Grab) || scripted_grab {
			// Keep holding even when the reticle moves off the island.
			let hit = self.raycast_sand().filter(|p| p.distance(self.camera.position) <= 5.0);
			return ToolCommand {
				mode: ToolMode::Grab,
				center: hit.map_or(Vec2::ZERO, |p| Vec2::new(p.x, p.z)),
				radius: (self.brush_radius * 0.36).clamp(0.18, 0.36),
				amount: if hit.is_some() { 1.0 } else { 0.0 },
				direction: Vec2::ZERO,
			};
		}
		let dig = self.left_action == Some(ToolMode::Dig) || scripted("dig");
		let deposit = (mouse_captured && input.mouse_held(MouseButton::Right)) || scripted("deposit");
		let push = (mouse_captured && input.mouse_held(MouseButton::Middle)) || scripted("push");
		if !(dig || deposit || push) {
			return ToolCommand::NONE;
		}
		let Some(hit) = self.raycast_sand() else { return ToolCommand::NONE };
		let center = Vec2::new(hit.x, hit.z);
		let radius = self.brush_radius;

		if dig && self.inventory.fill_fraction() < 1.0 {
			return ToolCommand {
				mode: ToolMode::Dig,
				center,
				radius,
				amount: 1.6 * dt.min(1.0 / 30.0),
				direction: Vec2::ZERO,
			};
		}
		if deposit && self.inventory.carried_volume > 1.0e-4 {
			let budget = self.inventory.take(DEPOSIT_VOLUME_RATE * dt.min(1.0 / 30.0));
			let peak = (budget / deposit_profile_integral(radius)).min(0.08);
			return ToolCommand { mode: ToolMode::Deposit, center, radius, amount: peak, direction: Vec2::ZERO };
		}
		if push {
			let forward = self.camera.forward();
			let direction = Vec2::new(forward.x, forward.z).normalize_or_zero();
			return ToolCommand {
				mode: ToolMode::Push,
				center,
				radius,
				amount: 1.2 * dt.min(1.0 / 30.0),
				direction,
			};
		}
		ToolCommand::NONE
	}

	pub fn frame_input(&mut self, input: &Input, dt: f32, mouse_captured: bool, aspect: f32) -> FrameInput {
		let tool = self.build_tool(input, dt, mouse_captured);
		let eye = self.camera.position;
		let eye_point = Vec2::new(eye.x, eye.z);
		let surface = self.field.water_surface_at(eye_point);
		let underwater = surface.map_or(false, |height| eye.y < height);
		FrameInput {
			view: self.camera.view_matrix(),
			proj: self.camera.projection_matrix(aspect),
			camera_position: eye,
			time: self.time,
			dt,
			sun_direction: self.sun_direction(),
			underwater,
			exposure: self.exposure,
			debug_mode: self.debug_mode,
			path_trace: self.path_trace,
			glossy_rays: self.glossy_rays,
			rock: self.rock.then_some(self.rock_position),
			tool,
			sand_fill: self.inventory.fill_fraction(),
			hud_dim: !mouse_captured,
			show_hud: true,
			window_center: Vec2::new(self.player.feet.x, self.player.feet.z),
			surface_height: surface.unwrap_or(0.0),
		}
	}

	pub fn domain_size(&self) -> f32 {
		self.domain_size
	}
}
