//! Modal, mouse-driven editor. All coordinates use physical window pixels.
use imgui::{Condition, Context, StyleColor};
use crate::{config::SimSettings, game::Game};

pub struct Panel {
	pub context: Context,
	pub open: bool,
	pub cursor: [f32;2],
	pub resume_capture: bool,
	confirm: bool,
}

impl Panel {
	pub fn new(scale: f32) -> Self {
		let mut context = Context::create();
		context.set_ini_filename(None);
		let scale = scale.clamp(1.0,2.0);
		context.io_mut().font_global_scale = scale;
		let style = context.style_mut();
		style.window_rounding = 9.0;
		style.frame_rounding = 4.0;
		style.window_padding = [16.0,14.0];
		style.frame_padding = [7.0,5.0];
		style.item_spacing = [8.0,8.0];
		style.scale_all_sizes(scale);
		style[StyleColor::WindowBg] = [0.035,0.065,0.087,0.97];
		style[StyleColor::TitleBgActive] = [0.05,0.20,0.23,1.0];
		style[StyleColor::SliderGrab] = [0.31,0.84,0.77,1.0];
		style[StyleColor::CheckMark] = [0.31,0.84,0.77,1.0];
		style[StyleColor::TabActive] = [0.08,0.36,0.37,1.0];
		Self { context, cursor: [-1.0,-1.0], open:false, resume_capture:false, confirm:false }
	}

	pub fn release(&mut self) {
		self.confirm = false;
		let io = self.context.io_mut();
		io.add_mouse_button_event(imgui::MouseButton::Left,false);
		io.add_mouse_button_event(imgui::MouseButton::Right,false);
		io.add_mouse_button_event(imgui::MouseButton::Middle,false);
	}

	pub fn build(&mut self, size: [f32;2], dt: f32, game: &mut Game, sim: &mut SimSettings, audio: &crate::audio::AudioMeters) -> bool {
		let io = self.context.io_mut();
		io.display_size = size;
		io.delta_time = dt.max(0.0001);
		let scale = io.font_global_scale;
		let ui = self.context.frame();
		let mut regenerate = false;
		let e = &mut game.environment;
		let mins = (e.hour*60.0).floor() as u32 % 1440;
		let width = (432.0*scale).min((size[0]-24.0).max(80.0));
		let height = (610.0*scale).min((size[1]-24.0).max(80.0));
		ui.window("Saltbound   /   Environment")
			.position([12.0,12.0],Condition::Always)
			.size([width,height],Condition::Always)
			.movable(false).resizable(false).collapsible(false).build(|| {
			ui.text_colored([0.49,0.92,0.84,1.0],format!("{:02}:{:02}    Sun {:+.1} deg    {:.0} fps",
				mins/60,mins%60,e.sun().y.asin().to_degrees(),ui.io().framerate));
			ui.text_disabled("Tab to return to the island");
			ui.separator();
			let _width = ui.push_item_width(width*0.52);
			if let Some(_tabs) = ui.tab_bar("Environment tabs") {
				if let Some(_tab) = ui.tab_item("Sky") {
					ui.checkbox("Run 24h cycle",&mut e.running);
					if ui.slider("Hour",0.0,23.999,&mut e.hour) { e.running = false; }
					for (i,(label,h)) in [("Dawn",6.0),("Noon",12.0),("Sunset",17.75),("Night",0.0)].iter().enumerate() {
						if i>0 { ui.same_line(); }
						if ui.button(*label) { e.hour=*h; e.running=false; }
					}
					ui.slider("Minutes per day",1.0,180.0,&mut e.minutes_per_day);
					ui.slider("East bearing",0.0,360.0,&mut e.bearing);
					ui.separator();
					ui.slider("Solar power",0.0,30.0,&mut e.sunlight);
					ui.slider("Sky intensity",0.0,2.5,&mut e.sky);
					ui.slider("Moonlight",0.0,5.0,&mut e.moonlight);
					ui.text_disabled("Scrubbing the clock pauses the cycle.");
				}
				if let Some(_tab) = ui.tab_item("Waves") {
					for (i,(label,a,p,c)) in [("Calm",0.1,6.5,0.0),("Swell",0.24,6.2,0.0),("Rough",0.42,5.2,0.6),("Storm",0.8,8.0,0.4),("Huge",1.3,10.0,0.3)].iter().enumerate() {
						if i>0 { ui.same_line(); }
						if ui.button(*label) { sim.swell_amplitude=*a; sim.swell_period=*p; e.cross_sea=*c; }
					}
					ui.slider("Amplitude (m)",0.0,2.0,&mut sim.swell_amplitude);
					ui.slider("Period (s)",2.5,14.0,&mut sim.swell_period);
					ui.slider("Direction offset",-180.0,180.0,&mut e.swell_angle);
					ui.slider("Cross sea",0.0,2.0,&mut e.cross_sea);
					ui.slider("Boundary drive",0.1,5.0,&mut sim.boundary_strength);
					ui.slider("Bed friction",0.005,0.08,&mut sim.manning_roughness);
					ui.slider("Short-wave damping",0.0,0.05,&mut sim.short_wave_damping);
					ui.slider("Ground water exchange",0.0,3.0,&mut sim.ground_exchange);
					ui.separator();
					ui.slider("Big wave height (m)",0.3,4.0,&mut sim.big_wave_height);
					ui.slider("Big wave duration (s)",4.0,16.0,&mut sim.big_wave_period);
					if ui.button("Send big wave") { game.big_wave_requested = true; }
					if game.big_wave_in_flight { ui.same_line(); ui.text_disabled("wave on its way..."); }
					ui.separator();
					ui.slider("Foam production",0.0,3.5,&mut sim.foam_gain);
					ui.slider("Foam life (s)",0.5,15.0,&mut sim.foam_life);
					ui.text_wrapped("New waves travel from the edge of the simulation. Allow time for them to reach the beach.");
				}
				if let Some(_tab) = ui.tab_item("Light") {
					ui.checkbox("Global illumination",&mut game.global_illumination);
					ui.checkbox("Contact shadows (screen AO)",&mut game.screen_ao);
					if game.global_illumination { ui.checkbox("Glossy rays (expensive)",&mut game.glossy_rays); }
					ui.checkbox("Rocks",&mut game.rock);
					ui.separator();
					ui.checkbox("Manual exposure",&mut game.fixed_exposure);
					if game.fixed_exposure { ui.slider("Exposure",0.01,6.0,&mut game.exposure); }
					else { ui.text(format!("Auto exposure  {:.3}",game.exposure)); }
					ui.slider("Bloom",0.0,0.35,&mut e.bloom);
					ui.slider("Vignette",0.0,0.6,&mut e.vignette);
					if ui.button("Reset lighting") {
						e.sunlight=12.0; e.sky=1.0; e.moonlight=1.0; e.bloom=0.05; e.vignette=0.15;
						game.fixed_exposure=false;
					}
				}
				if let Some(_tab) = ui.tab_item("Sand") {
					ui.slider("Mineral detail",0.0,1.6,&mut e.beach[0]);
					ui.slider("Ripple height",0.0,1.5,&mut e.beach[1]);
					ui.slider("Beach scatter",0.0,2.0,&mut e.beach[2]);
					ui.slider("Wet sheen",0.0,1.5,&mut e.beach[3]);
					ui.separator();
					ui.slider("Brush (m)",0.25,3.0,&mut game.brush_radius);
					ui.slider("Transport by water",0.0,3.0,&mut sim.sand_transport);
					ui.slider("Scour around solids",0.0,3.0,&mut sim.sand_scour);
					ui.slider("Levelling",0.0,1.0,&mut sim.sand_levelling);
					ui.slider("Recovery (s)",60.0,3600.0,&mut sim.sand_recovery);
					ui.slider("Water film (s)",1.0,20.0,&mut sim.sand_film_time);
					ui.separator();
					if ui.button("Reset sand and wave settings") {
						e.beach=[1.0;4];
						*sim=SimSettings::default(); e.swell_angle=0.0; e.cross_sea=0.0; game.brush_radius=0.7;
					}
					if self.confirm {
						ui.text_wrapped("Replace this island and discard terrain edits?");
						if ui.button("Regenerate") { regenerate=true; self.confirm=false; }
						ui.same_line();
						if ui.button("Cancel") { self.confirm=false; }
					} else if ui.button("New island...") { self.confirm=true; }
				}
				if let Some(_tab) = ui.tab_item("Rocks") {
					let handling = &mut game.rock_interaction.handling.settings;
					ui.checkbox("Lift any rock (no weight limit)",&mut handling.lift_any_weight);
					ui.slider("Throw strength (x)",1.0,100.0,&mut handling.throw_strength);
					ui.text_disabled("E: grab the rock under the reticle, hold to carry, release to throw.");
					ui.text_disabled("Granite weighs 2650 kg/m3: a 60 cm rock is about 130 kg.");
				}
				// ---- Ground cover ----
				if let Some(_tab) = ui.tab_item("Ground") {
					Self::ground_tab(ui, &mut game.ground.settings);
				}
				// ---- Vegetation ----
				if let Some(_tab) = ui.tab_item("Flora") {
					Self::flora_tab(ui, &mut game.flora, &mut game.flora_replant, &mut game.flora_rebuild);
				}
				// ---- Audio ----
				if let Some(_tab) = ui.tab_item("Audio") {
					Self::audio_tab(ui, &mut game.audio, audio);
				}
				if let Some(_tab) = ui.tab_item("View") {
					ui.checkbox("Fly mode",&mut game.player.fly_mode);
					ui.checkbox("Show HUD",&mut e.hud);
					ui.checkbox("Title statistics",&mut game.show_stats);
					let mut fov=game.camera.fov_y.to_degrees();
					if ui.slider("Vertical FOV",40.0,100.0,&mut fov) { game.camera.fov_y=fov.to_radians(); }
					ui.separator();
					for (mode,label) in [(0,"Final image"),(1,"Moisture"),(2,"Water depth"),(3,"Disturbance"),(4,"Normals"),(5,"FFT ocean only"),(7,"Wave elevation"),(8,"Flow and foam"),(9,"Breaking, foam and RTGI tiles")] {
						ui.radio_button(label,&mut game.debug_mode,mode);
					}
					ui.separator();
					ui.text_disabled("Global illumination");
					for (mode,label) in [(16,"Indirect light only"),(17,"Sky visibility (AO)"),(18,"Terrain bounce only"),(19,"Screen AO only")] {
						ui.radio_button(label,&mut game.debug_mode,mode);
					}
				}
			}
		});
		regenerate
	}
}

// ---- Audio ----
impl Panel {
	/// Master volume, mute and live meters of every water sound layer.
	fn audio_tab(ui: &imgui::Ui, settings: &mut crate::audio::AudioSettings, audio: &crate::audio::AudioMeters) {
		ui.checkbox("Mute", &mut settings.muted);
		ui.slider("Volume", 0.0, 1.5, &mut settings.volume);
		if !audio.active {
			ui.text_disabled("No audio output (disabled or no device).");
			return;
		}

		let decibels = |level: f32| 20.0 * level.max(1.0e-6).log10();
		ui.text(format!("Output peak {:+.1} dBFS    limiter {:+.1} dB", decibels(audio.peak), decibels(audio.limiter_gain)));
		ui.text(format!("Output gaps (underruns): {}", audio.underruns));
		ui.separator();
		ui.text_disabled("Water sound layers (RMS)");
		for (name, &level) in crate::audio::LAYER_NAMES.iter().zip(audio.layers.iter()) {
			let fraction = ((decibels(level) + 60.0) / 60.0).clamp(0.0, 1.0);
			imgui::ProgressBar::new(fraction)
				.overlay_text(format!("{name}  {:.0} dB", decibels(level)))
				.build(ui);
		}
	}
}

// ---- Ground cover ----
impl Panel {
	/// Soil under the palm grove, the litter on the ground and how the water treats it.
	fn ground_tab(ui: &imgui::Ui, settings: &mut crate::config::GroundSettings) {
		ui.checkbox("Soil under the palms",&mut settings.soil);
		ui.slider("Litter density",0.0,2.0,&mut settings.litter_density);
		ui.slider("Litter draw distance (m)",4.0,25.0,&mut settings.draw_distance);
		ui.checkbox("Water washes litter away",&mut settings.wash);
		ui.separator();
		ui.text_disabled("Forest floor scans");
		ui.slider("Texture strength",0.0,1.0,&mut settings.floor_texture);
		ui.slider("Tiling scale",0.5,2.0,&mut settings.floor_tiling);
		ui.checkbox("Parallax near the camera",&mut settings.floor_parallax);
		ui.separator();
		let mut bodies=settings.max_bodies as i32;
		if ui.slider("Pieces in the hands and air",1,64,&mut bodies) { settings.max_bodies=bodies.max(1) as usize; }
		ui.text_disabled("E: pick up a frond, branch or coconut under the reticle.");
		ui.text_disabled("Soil appears after the sand restarts (new island).");
	}
}

// ---- Vegetation ----
impl Panel {
	/// Planting density, draw distances, level of detail, the sun shadow map and the wind.
	fn flora_tab(ui: &imgui::Ui, flora: &mut crate::config::FloraSettings, replant: &mut bool, rebuild: &mut bool) {
		use crate::config::Quality;
		ui.checkbox("Vegetation", &mut flora.enabled);
		for (index, (label, quality)) in [("Low", Quality::Low), ("Medium", Quality::Medium), ("High", Quality::High), ("Ultra", Quality::Ultra)].into_iter().enumerate() {
			if index > 0 {
				ui.same_line();
			}
			if ui.button(label) {
				let (enabled, leaflet_width) = (flora.enabled, flora.leaflet_width);
				*flora = quality.flora();
				flora.enabled = enabled;
				flora.leaflet_width = leaflet_width;
				*replant = true;
			}
		}
		ui.slider("Density", 0.2, 3.0, &mut flora.density);
		if ui.is_item_deactivated_after_edit() {
			*replant = true;
		}
		ui.slider("Draw distance (m)", 40.0, 400.0, &mut flora.draw_distance);
		ui.slider("Grass distance (m)", 10.0, 120.0, &mut flora.grass_distance);
		ui.slider("Detail", 0.4, 3.0, &mut flora.detail);
		ui.separator();
		ui.checkbox("Sun shadows", &mut flora.shadows);
		ui.checkbox("Grass casts shadows", &mut flora.grass_shadows);
		ui.slider("Shadow area (m)", 32.0, 96.0, &mut flora.shadow_extent);
		ui.slider("Wind on plants", 0.0, 2.0, &mut flora.wind);
		ui.separator();
		ui.slider("Palm leaflet width (x)", 0.5, 6.0, &mut flora.leaflet_width);
		if ui.is_item_deactivated_after_edit() {
			*rebuild = true;
		}
		ui.text_disabled(format!("Leaflet width {:.1} cm; the models are rebuilt on release.", 5.8 * flora.leaflet_width));
		ui.text_disabled("Density and the presets plant the island anew.");
	}
}
