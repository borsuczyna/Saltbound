//! Per-frame glue between the player, the rock bodies (`physics::rock_bodies`) and the systems
//! that read rock state: the renderer and the GPU simulations get the moved instances (pose and
//! `RockMotion`), the probes carry the bodies' questions about sand and water to the GPU and
//! their answers back. Prints and furrows come from the sim's body maps; the sand a heavy impact
//! throws out of its crater is handed to the sand simulation (`sim::sand::craters`).

use glam::{DVec3, Vec2, Vec3};

use super::handling::{Hand, RockHandling};
use super::{RockField, RockInstance};
use crate::physics::probe_port::{ProbeAnswers, ProbeQuestions};
use crate::physics::rock_bodies::RockBodies;
use crate::physics::wading::WaterSample;
use crate::sim::sand::craters::SandCrater;
use crate::player::PlayerWorld;
use crate::world::heightfield::HeightField;

/// Instances to upload: every frame, since any body may move.
pub struct RockUpload {
	pub instances: Vec<RockInstance>,
	/// A rock came to rest, left its resting place or came loose: static rock data must refresh.
	pub refresh_static: bool,
}

/// Grab key state for one frame.
#[derive(Clone, Copy, Default)]
pub struct GrabInput {
	pub pressed: bool,
	pub held: bool,
}

pub struct RockInteraction {
	pub bodies: RockBodies,
	pub handling: RockHandling,
	refresh_static: bool,
}

impl RockInteraction {
	/// `domain` is the edge of the simulated square, metres.
	pub fn new(domain: f32) -> Self {
		Self { bodies: RockBodies::new(domain as f64), handling: RockHandling::default(), refresh_static: false }
	}

	/// A new rock field: every rock becomes a body, nothing is held.
	pub fn attach(&mut self, rocks: &mut RockField) {
		self.handling.clear();
		self.bodies.attach(&mut rocks.instances);
		self.refresh_static = true;
	}

	/// Hands first, then the physics step, then the poses back into the instances.
	pub fn update(&mut self, rocks: &mut RockField, hand: Hand, grab: GrabInput, dt: f32) {
		self.handling.update(&mut self.bodies, hand, grab.pressed, grab.held, dt);
		self.bodies.update(dt as f64);
		self.refresh_static |= self.bodies.write(&mut rocks.instances, dt);
	}

	/// Answers of the probes from frames that finished on the GPU.
	pub fn receive(&mut self, answers: &[ProbeAnswers]) {
		self.bodies.receive(answers);
	}

	/// What the bodies want to know about sand and water, for the GPU probes of this frame.
	pub fn ask(&mut self) -> ProbeQuestions {
		let mut questions = ProbeQuestions::default();
		self.bodies.ask(&mut questions);
		questions
	}

	/// Scripted presets: lifts `instance` as if the player had grabbed it.
	pub fn script_take(&mut self, instance: usize, hand: Hand) {
		self.handling.take(&mut self.bodies, instance, hand);
	}

	/// Scripted presets: throws the held rock.
	pub fn script_throw(&mut self, hand: Hand) {
		self.handling.script_throw(&mut self.bodies, hand);
	}

	/// The craters of this frame's impacts and the instances to upload.
	pub fn take_frame(&mut self, rocks: &RockField) -> (Vec<SandCrater>, Option<RockUpload>) {
		let upload = RockUpload { instances: rocks.instances.clone(), refresh_static: std::mem::take(&mut self.refresh_static) };
		let craters = std::mem::take(&mut self.bodies.engine.events.craters)
			.into_iter()
			.map(|c| SandCrater {
				at: Vec2::new(c.x as f32, c.z as f32),
				radius: c.radius as f32,
				volume: c.volume as f32,
				moisture: c.moisture as f32,
				velocity: c.velocity.as_vec3(),
			})
			.collect();
		(craters, Some(upload))
	}

	/// The ground the player walks on: sand and water from the CPU terrain mirror, rocks as bodies.
	pub fn player_world<'a>(&'a mut self, field: &'a HeightField) -> PlayerGround<'a> {
		PlayerGround { field, bodies: &mut self.bodies }
	}
}

pub struct PlayerGround<'a> {
	field: &'a HeightField,
	bodies: &'a mut RockBodies,
}

impl PlayerWorld for PlayerGround<'_> {
	fn sand_height(&self, at: Vec2) -> f32 {
		self.field.height_at(at)
	}

	fn water_sample(&self, at: Vec2) -> WaterSample {
		self.field.water_sample(at)
	}

	fn water_surface(&self, at: Vec2) -> Option<f32> {
		self.field.water_surface_at(at)
	}

	fn move_capsule(&mut self, feet: Vec3, displacement: Vec3, radius: f32, height: f32, dt: f32) -> (Vec3, bool) {
		let (moved, on_rock) =
			self.bodies.move_visitor(feet.as_dvec3(), displacement.as_dvec3(), radius as f64, height as f64, dt as f64);
		let moved = if moved.is_finite() { moved } else { DVec3::ZERO };
		(moved.as_vec3(), on_rock)
	}
}
