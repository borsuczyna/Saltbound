//! Game state: player, tools, sun and per-frame update logic.

use glam::{Vec2, Vec3};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::camera::Camera;
use crate::cli::Args;
use crate::input::Input;
use crate::player::Player;
use crate::renderer::{Feedback, FrameInput};
use crate::sim::sand::craters::SandCrater;
use crate::sim::sand::footsteps::Footing;
use crate::sim::sand::pour::{self, SandPour};
use crate::sim::sand_grid::tools::SandMound;
use crate::sim::inventory::Inventory;
use crate::sim::tools::{deposit_profile_integral, ToolCommand, ToolMode};
use crate::world::heightfield::HeightField;
use crate::world::island::Island;
use crate::world::rocks::handling::Hand;
use crate::world::rocks::interaction::{GrabInput, RockInteraction, RockUpload};
use crate::world::rocks::RockField;

/// Edge of the simulated square, metres (`DOMAIN_SIZE` in app.rs).
const DOMAIN_SIZE: f32 = 160.0;
const MIN_RADIUS: f32 = 0.25;
const MAX_RADIUS: f32 = 3.0;
const REACH: f32 = 14.0;
/// Sand volume handed over per second while depositing (m^3/s).
const DEPOSIT_VOLUME_RATE: f32 = 0.06;
/// Grab: farthest reticle hit that starts / steers a clump (m).
const GRAB_REACH: f32 = 5.0;
/// Grab: distance along the view ray the clump follows while the reticle misses the sand (m).
const GRAB_MISS_DISTANCE: f32 = 2.0;
/// Grab footprint radius limits (m); the default brush gives a 35 cm disc.
const GRAB_MIN_RADIUS: f32 = 0.12;
const GRAB_MAX_RADIUS: f32 = 0.22;
/// Scripted grab: sideways aim drift (m) and its timing in frames after the cut.
const GRAB_SCRIPT_DRIFT: f32 = 0.55;
const GRAB_SCRIPT_DRIFT_DELAY: f32 = 15.0;
const GRAB_SCRIPT_DRIFT_FRAMES: f32 = 50.0;

pub struct Game {
	pub camera: Camera,
	pub player: Player,
	pub field: HeightField,
	pub inventory: Inventory,
	pub brush_radius: f32,
	left_action: Option<ToolMode>,
	pub environment: crate::environment::Environment,
	pub exposure: f32,
	pub fixed_exposure: bool,
	pub debug_mode: u32,
	pub global_illumination: bool,
	pub screen_ao: bool,
	pub glossy_rays: bool,
	pub rock: bool,
	pub rock_position: Vec3,
	pub rocks: RockField,
	// ---- Rocks: lifting, throwing, rigid-body motion ----
	pub rock_interaction: RockInteraction,
	/// Moved rock instances for the renderer, produced by `frame_input`.
	pub rock_upload: Option<RockUpload>,
	previous_eye: Option<Vec3>,
	// ---- /Rocks ----
	pub show_stats: bool,
	/// Set by the panel's "Send big wave" button; consumed by the app, which starts the wave.
	pub big_wave_requested: bool,
	/// A big wave is still travelling through the simulation (shown in the panel).
	pub big_wave_in_flight: bool,
	pub time: f32,
	pub script_tool: Option<String>,
	pub frame: u32,
	domain_size: f32,
	/// Debug sand pour waiting for its release frame (particle system tests).
	pending_pour: Option<(u32, SandPour)>,
	// ---- Audio ----
	pub audio: crate::audio::AudioSettings,
	/// Scripted pit-and-channel excavation of the audio scenarios.
	excavation: Option<crate::excavation::ExcavationScript>,
	// ---- Ground cover ----
	pub ground: crate::world::ground_cover::GroundCover,
	// ---- Vegetation ----
	pub flora: crate::config::FloraSettings,
	/// Set by the panel when the island must be planted again (density, shadow map size).
	pub flora_replant: bool,
	/// Set by the panel when the plant models must be built again (leaflet width).
	pub flora_rebuild: bool,
	// ---- Root plates ----
	/// Hold of the roots on the sand: craters throw nothing out under the trees.
	pub roots: crate::sim::sand_grid::roots::RootMap,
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
		// ---- Audio scenarios ---- a scripted excavation also places the camera beside it.
		let excavation = script_tool
			.as_deref()
			.and_then(|kind| crate::excavation::ExcavationScript::plan(kind, &field, spawn, seaward));
		if let Some(viewpoint) = excavation.as_ref().map(|script| script.viewpoint()) {
			player.fly_mode = true;
			player.feet = viewpoint.eye - Vec3::Y * 1.75;
			camera.yaw = viewpoint.yaw;
			camera.pitch = viewpoint.pitch;
		}
		let sun_degrees = args.sun_elevation_deg.or(preset_sun).unwrap_or(10.0);
		// Sun sits ahead of the player, slightly to the side, over the sea.
		let rotation = 0.45f32;
		let sun_direction = Vec2::new(
			seaward.x * rotation.cos() - seaward.y * rotation.sin(),
			seaward.x * rotation.sin() + seaward.y * rotation.cos(),
		);
		// ---- Sand particle debug pour (presets "pour_*") ----
		let mut rock = args.rock;
		let rock_position = Self::shore_rock(island);
		let mut pending_pour = None;
		if let Some(setup) = args.preset.as_deref().and_then(pour::setup_for) {
			let ground = |point: Vec2| field.height_at(point);
			let (rig, disc) = pour::preset_rig(setup, spawn, seaward, ground, rock_position, sun_direction);
			player.feet = rig.eye - Vec3::Y * 1.75;
			camera.yaw = rig.yaw;
			camera.pitch = rig.pitch;
			rock |= setup.target == pour::PourTarget::Rock;
			pending_pour = Some((setup.release_frame, disc));
		}
		// ---- /Sand particle debug pour ----
		Self {
			camera,
			player,
			field,
			inventory: Inventory::default(),
			brush_radius: 0.7,
			left_action: None,
			environment: crate::environment::Environment::new(sun_degrees, sun_direction),
			exposure: args.exposure.unwrap_or(0.35),
			fixed_exposure: args.exposure.is_some(),
			debug_mode: args.debug_mode,
			global_illumination: args.global_illumination,
			screen_ao: args.screen_ao,
			glossy_rays: args.glossy_rays,
			rock,
			rock_position,
			rocks: RockField { instances: Vec::new() },
			rock_interaction: RockInteraction::new(DOMAIN_SIZE),
			rock_upload: None,
			previous_eye: None,
			show_stats: true,
			big_wave_requested: false,
			big_wave_in_flight: false,
			time: 0.0,
			script_tool,
			frame: 0,
			domain_size: DOMAIN_SIZE,
			pending_pour,
			audio: crate::audio::AudioSettings::default(),
			excavation,
			ground: crate::world::ground_cover::GroundCover::new(args.quality.ground_cover()),
			flora: args.quality.preferred_flora(),
			flora_replant: false,
			flora_rebuild: false,
			roots: crate::sim::sand_grid::roots::RootMap::empty(),
		}
	}

	/// The trunks of a new planting become fixed obstacles for the player and the rocks.
	pub fn attach_flora(&mut self, planting: &crate::world::flora::FloraPlanting) {
		let capsules: Vec<_> = planting
			.trunks
			.iter()
			.map(|trunk| crate::physics::obstacles::Capsule { from: trunk.from, to: trunk.to, radius: trunk.radius })
			.collect();
		self.rock_interaction.bodies.set_obstacles(&capsules);
	}

	/// Takes over the island's rock field; the reference position becomes the rock nearest to the player.
	pub fn attach_rocks(&mut self, rocks: RockField) {
		if let Some(nearest) = rocks.nearest(self.player.feet) {
			self.rock_position = nearest.center;
		}
		self.rocks = rocks;
		self.rock_interaction.attach(&mut self.rocks);
		self.rock_upload = None;
		self.ground.reset(); // ---- Ground cover ---- the solver was emptied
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

	/// Applies feedback from the GPU (sand removed, CPU terrain mirror, exposure).
	pub fn apply_feedback(&mut self, feedback: &Feedback) {
		self.inventory.add(feedback.removed_volume, feedback.removed_soil);
		if let Some(answers) = &feedback.probe_answers {
			self.rock_interaction.receive(std::slice::from_ref(answers));
		}
		if let Some(answer) = feedback.litter_pick {
			self.ground.receive(answer); // ---- Ground cover ----
		}
		self.ground.receive_broken(&feedback.broken_plants); // ---- Vegetation: plants that fell apart ----
		if let Some(window) = &feedback.window {
			let _scope = crate::profile!("terrain_mirror");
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

		// ---- Sand particle debug pour: P drops a clump-sized disc above the reticle ----
		if input.just_pressed(KeyCode::KeyP) {
			if let Some(hit) = self.raycast_sand() {
				self.pending_pour = Some((self.frame + 1, SandPour::clump_above(hit, 0.4)));
			}
		}
		if input.just_pressed(KeyCode::KeyF) {
			self.player.fly_mode = !self.player.fly_mode;
		}
		let scrub = input.held(KeyCode::KeyT) as i32 - input.held(KeyCode::KeyY) as i32;
		if scrub != 0 {
			self.environment.running = false;
			self.environment.hour = (self.environment.hour + scrub as f32 * dt * 0.6).rem_euclid(24.0);
		}
		let player_scope = crate::profile!("player");
		self.player.update(input, &self.camera, &mut self.rock_interaction.player_world(&self.field), dt);
		self.camera.position = self.player.eye_position();
		drop(player_scope);
		self.update_rocks(input, dt, mouse_captured);
	}

	// ---- Rocks: E lifts the rock under the reticle (if light enough), releasing E throws it ----
	fn update_rocks(&mut self, input: &Input, dt: f32, mouse_captured: bool) {
		let eye = self.camera.position;
		let velocity = self.previous_eye.map_or(Vec3::ZERO, |previous| (eye - previous) / dt.max(1.0e-4));
		self.previous_eye = Some(eye);
		let hand = Hand { eye, forward: self.camera.forward(), velocity };
		let mut grab = GrabInput { pressed: mouse_captured && input.just_pressed(KeyCode::KeyE), held: input.held(KeyCode::KeyE) };
		crate::rock_script::drive(self, hand, &mut grab);
		// ---- Ground cover ---- E on a piece of litter lifts it (unless a rock lies nearer).
		if grab.pressed && self.ground.take(&mut self.rock_interaction, hand) {
			grab.pressed = false;
		}
		let rocks_scope = crate::profile!("rocks_and_bodies");
		self.rock_interaction.update(&mut self.rocks, hand, grab, dt);
		drop(rocks_scope);
		let ground_scope = crate::profile!("ground_cover");
		self.ground.update(&mut self.rock_interaction, eye, dt);
		drop(ground_scope);
	}

	/// "Too heavy to lift" and similar feedback for the window title.
	pub fn rock_hint(&self) -> Option<&str> {
		self.rock_interaction.handling.hint().or_else(|| self.ground.hint())
	}
	// ---- /Rocks ----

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
		// ---- Sand: scripted close-up tool demo ----
		if let Some(command) = crate::sand_script::scripted_tool_demo(self, dt) {
			return command;
		}
		// ---- /Sand ----
		// ---- Audio scenarios ----
		if let Some(script) = self.excavation.as_mut() {
			return script.next(&self.field, self.frame, dt);
		}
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
		let scripted_grab = self.scripted_grab();
		if self.left_action == Some(ToolMode::Grab) || scripted_grab.is_some() {
			return self.grab_tool(scripted_grab.unwrap_or(0.0));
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

		if dig {
			return ToolCommand {
				mode: ToolMode::Dig,
				center,
				radius,
				amount: 1.6 * dt.min(1.0 / 30.0),
				direction: Vec2::ZERO,
				..ToolCommand::NONE
			};
		}
		if deposit && self.inventory.carried_volume > 1.0e-4 {
			let handful = self.inventory.take(DEPOSIT_VOLUME_RATE * dt.min(1.0 / 30.0));
			let peak = (handful.volume / deposit_profile_integral(radius)).min(0.08);
			return ToolCommand {
				mode: ToolMode::Deposit,
				center,
				radius,
				amount: peak,
				direction: Vec2::ZERO,
				soil: handful.soil,
				..ToolCommand::NONE
			};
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
				..ToolCommand::NONE
			};
		}
		ToolCommand::NONE
	}

	// ---- Grab (sand clumps) ----

	/// Scripted grab for test presets: "grab" holds frames 6..120, "grab@START-END" holds
	/// START..END. Returns how far (m) the aim has drifted sideways, so screenshots show the
	/// carried clump next to its hole.
	fn scripted_grab(&self) -> Option<f32> {
		let script = self.script_tool.as_deref()?;
		let (start, end) = match script.strip_prefix("grab") {
			Some("") => (6, 120),
			Some(window) => {
				let (start, end) = window.strip_prefix('@')?.split_once('-')?;
				(start.parse().ok()?, end.parse().ok()?)
			}
			None => return None,
		};
		if self.frame < start || self.frame >= end {
			return None;
		}
		let held_frames = (self.frame - start) as f32;
		let drift = ((held_frames - GRAB_SCRIPT_DRIFT_DELAY) / GRAB_SCRIPT_DRIFT_FRAMES).clamp(0.0, 1.0);
		Some(GRAB_SCRIPT_DRIFT * drift * drift * (3.0 - 2.0 * drift))
	}

	/// Grab command: the held clump follows the reticle's hit on the sand, or a point along the
	/// view ray while the reticle points elsewhere (the clump is kept until the button is released).
	fn grab_tool(&self, sideways_drift: f32) -> ToolCommand {
		let forward = self.camera.forward();
		let hit = self.raycast_sand().filter(|point| point.distance(self.camera.position) <= GRAB_REACH);
		let aim_point =
			hit.unwrap_or(self.camera.position + forward * GRAB_MISS_DISTANCE) + self.camera.right() * sideways_drift;
		ToolCommand {
			mode: ToolMode::Grab,
			center: Vec2::new(aim_point.x, aim_point.z),
			radius: (self.brush_radius * 0.25).clamp(GRAB_MIN_RADIUS, GRAB_MAX_RADIUS),
			amount: if hit.is_some() { 1.0 } else { 0.0 },
			direction: Vec2::ZERO,
			soil: 0.0,
			aim_point,
			aim_yaw: forward.x.atan2(forward.z),
		}
	}

	pub fn frame_input(&mut self, input: &Input, dt: f32, mouse_captured: bool, aspect: f32) -> FrameInput {
		let tool_scope = crate::profile!("sand_tool");
		let tool = self.build_tool(input, dt, mouse_captured);
		drop(tool_scope);
		let eye = self.camera.position;
		let eye_point = Vec2::new(eye.x, eye.z);
		let surface = self.field.water_surface_at(eye_point);
		let underwater = surface.map_or(false, |height| eye.y < height);
		let footing = self.footing();
		let (craters, rock_upload) = self.rock_interaction.take_frame(&self.rocks);
		let (sand_mounds, mut sand_launches) = self.throw_out(&craters);
		sand_launches.extend(self.take_due_pour());
		self.rock_upload = rock_upload;
		let probe_questions = self.rock_interaction.ask();
		let ground_scope = crate::profile!("ground_cover");
		let ground = self.ground.frame(&self.rock_interaction, eye, self.raycast_sand()); // ---- Ground cover ----
		drop(ground_scope);
		FrameInput {
			view: self.camera.view_matrix(),
			proj: self.camera.projection_matrix(aspect),
			camera_position: eye,
			time: self.time,
			dt,
			sun_direction: self.environment.sun(),
			environment: self.environment,
			underwater,
			exposure: self.exposure,
			debug_mode: self.debug_mode,
			global_illumination: self.global_illumination,
			screen_ao: self.screen_ao,
			glossy_rays: self.glossy_rays,
			rock: self.rock.then_some(self.rock_position),
			tool,
			hud_dim: !mouse_captured,
			show_hud: self.environment.hud,
			window_center: Vec2::new(self.player.feet.x, self.player.feet.z),
			footing,
			surface_height: surface.unwrap_or(0.0),
			sand_launches,
			sand_mounds,
			probe_questions,
			ground,
			flora: self.flora,
		}
	}

	// ---- Sand: footprints and craters ----
	/// The feet that leave prints in the sand this frame. Standing on a stone the feet are above the
	/// sand and print nothing. The "walk" script replaces the player with a virtual walker in front
	/// of the preset camera.
	fn footing(&self) -> Footing {
		let (feet, walking) = if self.script_tool.as_deref() == Some(crate::sand_script::WALK_SCRIPT) {
			crate::sand_script::scripted_walker(self)
		} else {
			let feet = self.player.feet;
			let ground = self.field.height_at(Vec2::new(feet.x, feet.z));
			let grounded = feet.y - ground < 0.05;
			(feet, grounded && !self.player.fly_mode && !self.player.swimming)
		};
		let at = Vec2::new(feet.x, feet.z);
		Footing { feet, walking, on_stone: false, water_depth: self.field.water_depth_at(at) }
	}

	/// The sand heavy impacts throw out of their craters: hollows taken out and sand set flying.
	fn throw_out(&self, craters: &[SandCrater]) -> (Vec<SandMound>, Vec<SandPour>) {
		let mut mounds = Vec::new();
		let mut launches = Vec::new();
		for crater in craters {
			// ---- Root plates ---- the roots keep their sand: less is thrown out under a tree.
			let Some(crater) = crate::sim::sand::craters::held_by_roots(crater, &self.roots) else { continue };
			let crater = &crater;
			let ahead = crater.at + Vec2::new(crater.velocity.x, crater.velocity.z).normalize_or_zero() * (1.15 * crater.radius);
			let (hollows, launch) = crate::sim::sand::craters::throw_out(crater, self.field.height_at(ahead));
			mounds.extend(hollows);
			launches.push(launch);
		}
		(mounds, launches)
	}
	// ---- /Sand ----
	/// The debug pour whose release frame has come, if any.
	fn take_due_pour(&mut self) -> Option<SandPour> {
		let (frame, _) = self.pending_pour?;
		if self.frame < frame {
			return None;
		}
		self.pending_pour.take().map(|(_, disc)| disc)
	}

	pub fn domain_size(&self) -> f32 {
		self.domain_size
	}
}
