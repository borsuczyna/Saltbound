//! Window, event loop and the per-frame driver.

use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use crate::cli::Args;
use crate::game::Game;
use crate::input::Input;
use crate::renderer::Renderer;
use crate::world::heightfield::HeightField;
use crate::world::island::{Island, IslandParams};
use crate::world::ground_cover::ground_map::{GroundMap, GROUND_MAP_TEXELS}; // ---- Ground cover ----
use crate::world::rocks::RockField;
use crate::world::flora::{FloraLibrary, LeafletShape, PlantingInput};

const DOMAIN_SIZE: f32 = 160.0;
const BUILD_STAMP: u64 = parse_stamp(env!("BUILD_STAMP"));

/// Initial terrain of an island with the bowls of its rock field stamped into the sand.
fn build_terrain(island: &Island, resolution: usize, seed: u32) -> (Vec<[f32; 4]>, RockField) {
	let mut terrain = island.generate(resolution);
	let rocks = RockField::generate(island, seed);
	rocks.stamp_sand(&mut terrain, resolution, DOMAIN_SIZE);
	if std::env::var("SALTBOUND_ROCK_LOG").is_ok() {
		for (index, rock) in rocks.instances.iter().enumerate() {
			let archetype = crate::world::rocks::archetypes::ARCHETYPES[rock.archetype].name;
			println!(
				"rock {index}: {archetype} centre {:.2?} scale {:.2} radius {:.2} embedded {:.2} m, {:.0} kg",
				rock.center, rock.scale, rock.radius, rock.embed_depth, rock.mass
			);
		}
	}
	(terrain, rocks)
}

/// Plants the island's vegetation (deterministic per seed) for the renderer and the physics.
fn plant_flora(renderer: &mut Renderer, game: &mut Game, island: &Island, library: &FloraLibrary) {
	let input = PlantingInput { island, rocks: &game.rocks.instances, library, seed: island.params.seed, density: game.flora.density };
	let planting = crate::world::flora::plant(&input);
	println!("flora: {} plants and tussocks, {} trunk colliders", planting.plants.len(), planting.trunks.len());
	renderer.set_flora(library, &planting, &game.flora);
	game.attach_flora(&planting);
	// ---- Root plates ---- no digging under the trees
	let roots = crate::sim::sand_grid::roots::RootMap::plant(library, &planting.plants, crate::sim::images::ROOT_CELLS as usize, DOMAIN_SIZE);
	renderer.set_root_map(&roots);
	game.roots = roots;
}

/// Compile-time parse of the build timestamp (seconds) used to identify the running binary.
const fn parse_stamp(text: &str) -> u64 {
	let bytes = text.as_bytes();
	let mut value = 0u64;
	let mut index = 0;
	while index < bytes.len() {
		value = value * 10 + (bytes[index] - b'0') as u64;
		index += 1;
	}
	value
}

struct Running {
	window: Arc<Window>,
	renderer: Renderer,
	panel: crate::panel::Panel,
	game: Game,
	island: Island,
	last_frame: Instant,
	stats_timer: f32,
	stats_frames: u32,
	mouse_captured: bool,
	/// Index of the preset currently being rendered in `--shoot-all` mode.
	shoot_index: usize,
	// ---- Audio ----
	audio: crate::audio::AudioSystem,
	// ---- Vegetation ---- every model at every level, generated once
	flora_library: FloraLibrary,
}

pub struct App {
	args: Args,
	input: Input,
	running: Option<Running>,
	exit_requested: bool,
}

impl App {
	pub fn new(args: Args) -> Self {
		Self { args, input: Input::default(), running: None, exit_requested: false }
	}

	pub fn run(mut self) {
		crate::profiler::init_main_thread();
		let event_loop = EventLoop::new().unwrap();
		event_loop.set_control_flow(ControlFlow::Poll);
		event_loop.run_app(&mut self).unwrap();
	}

	fn create(&self, event_loop: &ActiveEventLoop) -> Running {
		let attributes = Window::default_attributes()
			.with_title("Saltbound")
			.with_inner_size(PhysicalSize::new(1920, 1080));
		let window = Arc::new(event_loop.create_window(attributes).unwrap());
		let resolution = self.args.quality.sim_resolution();
		let island = Island::new(IslandParams { seed: self.args.seed, domain_size: DOMAIN_SIZE, ..Default::default() });
		let (terrain, rocks) = build_terrain(&island, resolution as usize, self.args.seed);
		let mut renderer = Renderer::new(
			&window,
			self.args.validation,
			resolution,
			self.args.quality.water_resolution(),
			DOMAIN_SIZE,
			&terrain,
			self.args.seed,
			self.args.quality.global_illumination(),
		);
		renderer.set_rocks(&rocks.instances);
		renderer.set_ground(&GroundMap::bake(&island, GROUND_MAP_TEXELS)); // ---- Ground cover ----
		println!(
			"renderer ready on {} ({resolution}x{resolution} sand, {water}x{water} water)",
			renderer.device_name(),
			water = self.args.quality.water_resolution(),
		);
		let field = HeightField::new(resolution as usize, DOMAIN_SIZE, terrain);
		let mut game_args = self.args.clone();
		if self.args.shoot_all.is_some() {
			game_args.preset = Some(crate::preset::PRESETS[0].name.to_string());
		}
		let mut game = Game::new(&island, field, &game_args);
		Self::apply_sea_state(&mut renderer, &mut game, game_args.preset.as_deref());
		let audio = crate::audio::AudioSystem::new(self.audio_mode());
		game.attach_rocks(rocks);
		let flora_library = FloraLibrary::generate_shaped(LeafletShape { width: game.flora.leaflet_width });
		plant_flora(&mut renderer, &mut game, &island, &flora_library);
		let mut panel = crate::panel::Panel::new(window.scale_factor() as f32);
		renderer.init_overlay(&mut panel.context);
		Running {
			window,
			renderer,
			panel,
			game,
			island,
			last_frame: Instant::now(),
			stats_timer: 0.0,
			stats_frames: 0,
			mouse_captured: false,
			shoot_index: 0,
			audio,
			flora_library,
		}
	}

	// ---- Audio ----
	fn audio_mode(&self) -> crate::audio::AudioMode {
		if let Some(path) = &self.args.audio_capture {
			return crate::audio::AudioMode::Capture {
				path: path.clone(),
				seconds: self.args.audio_seconds,
				start_seconds: self.args.audio_start,
			};
		}
		if self.args.no_audio || self.args.screenshot.is_some() || self.args.shoot_all.is_some() {
			return crate::audio::AudioMode::Off;
		}
		crate::audio::AudioMode::Device
	}

	/// Audio scenario presets run on a calm sea; every other preset uses the default swell.
	fn apply_sea_state(renderer: &mut Renderer, game: &mut Game, preset: Option<&str>) {
		let Some(name) = preset else { return };
		let defaults = crate::config::SimSettings::default();
		let state = crate::preset::sea_state(name).unwrap_or(crate::preset::SeaState {
			swell_amplitude: defaults.swell_amplitude,
			swell_period: defaults.swell_period,
			cross_sea: 1.0,
		});
		let settings = &mut renderer.simulation.settings;
		settings.swell_amplitude = state.swell_amplitude;
		settings.swell_period = state.swell_period;
		game.environment.cross_sea = state.cross_sea;
	}

	fn set_capture(running: &mut Running, capture: bool) {
		running.mouse_captured = capture;
		if capture {
			let window = &running.window;
			window
				.set_cursor_grab(CursorGrabMode::Locked)
				.or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
				.ok();
			window.set_cursor_visible(false);
		} else {
			running.window.set_cursor_grab(CursorGrabMode::None).ok();
			running.window.set_cursor_visible(true);
		}
	}

	fn frame(&mut self) {
		crate::profiler::frame_boundary();
		let Some(running) = self.running.as_mut() else { return };
		let size = running.window.inner_size();
		let now = Instant::now();
		if size.width == 0 || size.height == 0 {
			// Minimised: keep the clock current so the first frame after restore has a normal dt.
			running.last_frame = now;
			return;
		}
		let elapsed = (now - running.last_frame).as_secs_f32().min(0.25);
		let mut dt = elapsed.min(1.0 / 30.0);
		if self.args.screenshot.is_some() || self.args.shoot_all.is_some() || self.args.audio_capture.is_some() {
			// Deterministic simulation for comparable screenshots.
			dt = 1.0 / 60.0;
		}
		running.last_frame = now;

		if self.input.just_pressed(KeyCode::Escape) {
			if running.mouse_captured {
				Self::set_capture(running, false);
			} else {
				self.exit_requested = true;
			}
		}
		let panel_scope = crate::profile!("panel");
		let audio_meters = running.audio.meters();
		let display = [size.width as f32,size.height as f32];
		let regenerate = running.panel.open && running.panel.build(
			display, elapsed, &mut running.game, &mut running.renderer.simulation.settings, &audio_meters,
		);
		let profiler_window = !running.panel.open && crate::profiler::overlay_visible();
		if profiler_window {
			running.panel.build_profiler_window(display, elapsed);
		}
		drop(panel_scope);
		let mut replant = std::mem::take(&mut running.game.flora_replant);
		if std::mem::take(&mut running.game.flora_rebuild) {
			let _scope = crate::profile!("flora_rebuild");
			let shape = LeafletShape { width: running.game.flora.leaflet_width };
			running.flora_library = FloraLibrary::generate_shaped(shape);
			running.renderer.invalidate_flora_geometry();
			replant = true;
		}
		if regenerate {
			let _scope = crate::profile!("island_regenerate");
			let seed = running.game.frame.wrapping_add(self.args.seed).wrapping_mul(2654435761);
			running.island = Island::new(IslandParams { seed, domain_size: DOMAIN_SIZE, ..Default::default() });
			let (terrain, rocks) = build_terrain(&running.island, running.renderer.resolution as usize, seed);
			running.renderer.reset_terrain(&terrain);
			running.renderer.set_rocks(&rocks.instances);
			running.renderer.set_ground(&GroundMap::bake(&running.island, GROUND_MAP_TEXELS)); // ---- Ground cover ----
			running.game.attach_rocks(rocks);
			running.game.field = HeightField::new(running.renderer.resolution as usize, DOMAIN_SIZE, terrain);
			plant_flora(&mut running.renderer, &mut running.game, &running.island, &running.flora_library);
		} else if replant {
			let _scope = crate::profile!("flora_replant");
			plant_flora(&mut running.renderer, &mut running.game, &running.island, &running.flora_library);
		}

		if std::mem::take(&mut running.game.big_wave_requested) {
			running.renderer.simulation.send_big_wave();
		}
		running.game.big_wave_in_flight = running.renderer.simulation.big_wave_in_flight();

		// ---- Audio scenarios ---- some presets change the sea while running.
		if let Some(preset) = self.args.preset.as_deref() {
			let default_amplitude = crate::config::SimSettings::default().swell_amplitude;
			if let Some(amplitude) = crate::preset::scheduled_swell(preset, running.game.time, default_amplitude) {
				running.renderer.simulation.settings.swell_amplitude = amplitude;
			}
		}
		running.game.environment.advance(elapsed);
		let update_scope = crate::profile!("game_update");
		running.game.update(&self.input, dt, running.mouse_captured);
		drop(update_scope);
		let aspect = size.width as f32 / size.height as f32;
		let input_scope = crate::profile!("frame_input");
		let frame_input = running.game.frame_input(&self.input, dt, running.mouse_captured, aspect);
		drop(input_scope);
		if let Some(upload) = running.game.rock_upload.take() {
			let _scope = crate::profile!("rock_upload");
			running.renderer.update_rocks(&upload);
		}
		let gui_scope = crate::profile!("imgui_render");
		let gui = if running.panel.open || profiler_window { Some(running.panel.context.render()) } else { None };
		drop(gui_scope);
		let render_scope = crate::profile!("render");
		let feedback = running.renderer.render(&frame_input,gui);
		drop(render_scope);
		let feedback_scope = crate::profile!("apply_feedback");
		running.game.apply_feedback(&feedback);
		drop(feedback_scope);
		// ---- Audio ----
		let audio_scope = crate::profile!("audio_update");
		let forward = running.game.camera.forward();
		running.audio.update(
			feedback.acoustics.as_ref(),
			glam::Vec2::new(forward.x, forward.z),
			frame_input.underwater,
			dt,
			&running.game.audio,
		);
		drop(audio_scope);
		if running.audio.capture_finished() {
			self.exit_requested = true;
		}
		self.input.end_frame();

		running.stats_timer += dt;
		running.stats_frames += 1;
		if running.stats_timer >= 0.5 {
			let fps = running.stats_frames as f32 / running.stats_timer;
			if running.game.show_stats {
				running.window.set_title(&format!(
					"Saltbound b{} | {:.0} fps ({:.2} ms) | sand {:.2} m3 | sun {:.0} deg | exposure {:.2} | view {} | GI {} | rock {}{}",
					BUILD_STAMP % 100000,
					fps,
					1000.0 / fps,
					running.game.inventory.carried_volume,
					running.game.environment.sun().y.asin().to_degrees(),
					running.game.exposure,
					running.game.debug_mode,
					if running.game.global_illumination { "on" } else { "off" },
					if running.game.rock { "on" } else { "off" },
					running.game.rock_hint().map(|hint| format!(" | {hint}")).unwrap_or_default(),
				));
			} else {
				running.window.set_title("Saltbound");
			}
			running.stats_timer = 0.0;
			running.stats_frames = 0;
		}

		// ---- Development: SALTBOUND_SHOT_SERIES=250,256,... also saves <stem>_<frame>.png ----
		if let (Some(path), Ok(series)) = (&self.args.screenshot, std::env::var("SALTBOUND_SHOT_SERIES")) {
			let frame = running.game.frame;
			if series.split(',').filter_map(|entry| entry.trim().parse::<u32>().ok()).any(|entry| entry == frame) {
				let stem = path.trim_end_matches(".png");
				running.renderer.save_screenshot(&format!("{stem}_{frame}.png"));
			}
		}
		if let Some(path) = &self.args.screenshot {
			let target_frame = self.args.screenshot_frame.unwrap_or_else(|| {
				self.args.preset.as_deref().and_then(crate::preset::find).map_or(240, |preset| preset.frames)
			});
			if let Some(capture) = sequence_capture(running.game.frame, target_frame, &self.args) {
				running.renderer.save_screenshot(&sequence_path(path, capture.frame, capture.is_sequence));
				// An audio capture keeps running until its own length is reached.
				self.exit_requested = capture.is_last && self.args.audio_capture.is_none();
			}
		}
	}
}

/// One frame of a `--screenshot` capture (a single image, or one step of an `--every` / `--count` sequence).
struct SequenceCapture {
	frame: u32,
	is_sequence: bool,
	is_last: bool,
}

fn sequence_capture(frame: u32, first_frame: u32, args: &Args) -> Option<SequenceCapture> {
	let is_sequence = args.sequence_interval > 0 && args.sequence_count > 1;
	if !is_sequence {
		return (frame == first_frame).then_some(SequenceCapture { frame, is_sequence, is_last: true });
	}

	let offset = frame.checked_sub(first_frame)?;
	let index = offset / args.sequence_interval;
	let on_step = offset % args.sequence_interval == 0;
	(on_step && index < args.sequence_count).then_some(SequenceCapture {
		frame,
		is_sequence,
		is_last: index + 1 == args.sequence_count,
	})
}

/// "shot.png" becomes "shot_0420.png" for sequence frames.
fn sequence_path(path: &str, frame: u32, is_sequence: bool) -> String {
	if !is_sequence {
		return path.to_string();
	}

	let stem = path.strip_suffix(".png").unwrap_or(path);
	format!("{stem}_{frame:04}.png")
}

impl App {
	/// `--shoot-all`: captures the current preset when its frame is reached, then loads the next one
	/// (fresh terrain, camera and sun) inside the same process.
	fn shoot_all_step(&mut self) {
		let Some(directory) = self.args.shoot_all.clone() else { return };
		let Some(running) = self.running.as_mut() else { return };
		let presets = crate::preset::PRESETS;
		let preset = &presets[running.shoot_index];
		if running.game.frame != preset.frames {
			return;
		}
		std::fs::create_dir_all(&directory).ok();
		running.renderer.save_screenshot(&format!("{directory}/{}.png", preset.name));

		running.shoot_index += 1;
		let Some(next) = presets.get(running.shoot_index) else {
			self.exit_requested = true;
			return;
		};
		let resolution = running.renderer.resolution as usize;
		running.island = Island::new(IslandParams { seed: self.args.seed, domain_size: DOMAIN_SIZE, ..Default::default() });
		let (terrain, rocks) = build_terrain(&running.island, resolution, self.args.seed);
		running.renderer.reset_terrain(&terrain);
		running.renderer.set_rocks(&rocks.instances);
		running.renderer.set_ground(&GroundMap::bake(&running.island, GROUND_MAP_TEXELS)); // ---- Ground cover ----
		let field = HeightField::new(resolution, DOMAIN_SIZE, terrain);
		let mut game_args = self.args.clone();
		game_args.preset = Some(next.name.to_string());
		running.game = Game::new(&running.island, field, &game_args);
		Self::apply_sea_state(&mut running.renderer, &mut running.game, game_args.preset.as_deref());
		running.game.attach_rocks(rocks);
		plant_flora(&mut running.renderer, &mut running.game, &running.island, &running.flora_library);
	}
}

impl ApplicationHandler for App {
	fn resumed(&mut self, event_loop: &ActiveEventLoop) {
		if self.running.is_none() {
			let mut running = self.create(event_loop);
			if self.args.screenshot.is_none() && self.args.shoot_all.is_none() {
				Self::set_capture(&mut running, true);
			}
			self.running = Some(running);
		}
	}

	fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
		match event {
			WindowEvent::CloseRequested => event_loop.exit(),
			WindowEvent::Resized(size) => {
				if let Some(running) = self.running.as_mut() {
					if size.width > 0 && size.height > 0 {
						running.renderer.resize(size.width, size.height);
					}
				}
			}
			WindowEvent::KeyboardInput { event, .. } => {
				if let PhysicalKey::Code(code) = event.physical_key {
					if code == KeyCode::F3 {
						if event.state == ElementState::Pressed && !event.repeat {
							crate::profiler::toggle_overlay();
						}
						return;
					}
					if let Some(r) = self.running.as_mut() {
						if code == KeyCode::Tab || (r.panel.open && code == KeyCode::Escape) {
							if event.state == ElementState::Pressed && !event.repeat {
								self.input = Input::default();
								if r.panel.open {
									r.panel.release();
									r.panel.open = false;
									let capture = r.panel.resume_capture;
									Self::set_capture(r,capture);
								} else {
									r.panel.resume_capture = r.mouse_captured;
									r.panel.open = true;
								r.panel.context.io_mut().add_mouse_pos_event(r.panel.cursor);
									Self::set_capture(r,false);
								}
							}
							return;
						}
						if r.panel.open { return; }
					}
					match event.state {
						ElementState::Pressed => self.input.key_down(code),
						ElementState::Released => self.input.key_up(code),
					}
				}
			}
			WindowEvent::CursorMoved { position, .. } => {
				if let Some(r) = self.running.as_mut() {
					r.panel.cursor = [position.x as f32,position.y as f32];
					if r.panel.open {
						r.panel.context.io_mut().add_mouse_pos_event(r.panel.cursor);
					}
				}
			}
			WindowEvent::MouseInput { state, button, .. } => {
				let down = state == ElementState::Pressed;
				if let Some(running) = self.running.as_mut() {
					if running.panel.open {
						let b = match button {
							winit::event::MouseButton::Left => imgui::MouseButton::Left,
							winit::event::MouseButton::Middle => imgui::MouseButton::Middle,
							winit::event::MouseButton::Right => imgui::MouseButton::Right,
							_ => return,
						};
						running.panel.context.io_mut().add_mouse_button_event(b,down);
						return;
					}
					if down && !running.mouse_captured {
						Self::set_capture(running, true);
						return;
					}
				}
				self.input.button(button, down);
			}
			WindowEvent::MouseWheel { delta, .. } => {
				let wheel = match delta {
					MouseScrollDelta::LineDelta(_, y) => y,
					MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
				};
				if let Some(r) = self.running.as_mut().filter(|r| r.panel.open) {
					r.panel.context.io_mut().add_mouse_wheel_event([0.0,wheel]);
				} else { self.input.wheel += wheel; }
			}
			WindowEvent::Focused(false) => {
				self.input = Input::default();
				if let Some(r) = self.running.as_mut() {
					r.panel.resume_capture = false;
					r.panel.release();
					Self::set_capture(r,false);
				}
			}
			WindowEvent::RedrawRequested => {
				self.frame();
				self.shoot_all_step();
				if self.exit_requested {
					event_loop.exit();
				}
			}
			_ => {}
		}
	}

	fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
		if let DeviceEvent::MouseMotion { delta } = event {
			self.input.mouse_delta += glam::Vec2::new(delta.0 as f32, delta.1 as f32);
		}
	}

	fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
		if let Some(running) = &self.running {
			running.window.request_redraw();
		}
	}
}
