//! Per-frame glue between the player, the rock dynamics and the systems that consume rock state:
//! the renderer (moved instances) and the sand detail editing (contacts and imprints).

use super::dynamics::RockDynamics;
use super::handling::{Hand, RockHandling};
use super::sand_contact::{RockImprint, RockSandFrame, RockSite};
use super::{RockField, RockInstance};
use crate::world::heightfield::HeightField;

/// Instances to upload because some rock moved.
pub struct RockUpload {
	pub instances: Vec<RockInstance>,
	/// A rock came to rest or left its resting place: static rock data (height map) must refresh.
	pub refresh_static: bool,
}

/// Grab key state for one frame.
#[derive(Clone, Copy, Default)]
pub struct GrabInput {
	pub pressed: bool,
	pub held: bool,
}

pub struct RockInteraction {
	pub dynamics: RockDynamics,
	pub handling: RockHandling,
	imprints: Vec<RockImprint>,
	moved: bool,
	refresh_static: bool,
}

impl RockInteraction {
	pub fn new() -> Self {
		Self { dynamics: RockDynamics::new(), handling: RockHandling::default(), imprints: Vec::new(), moved: false, refresh_static: false }
	}

	/// A new rock field was attached: nothing is held or moving any more.
	pub fn reset(&mut self) {
		self.dynamics.clear();
		self.handling.clear();
		self.imprints.clear();
		self.moved = false;
		self.refresh_static = false;
	}

	pub fn update(&mut self, rocks: &mut RockField, field: &HeightField, hand: Hand, grab: GrabInput, dt: f32) {
		let instances = &mut rocks.instances;
		if grab.pressed && self.handling.grab(hand, instances, &mut self.dynamics, &mut self.imprints) {
			self.refresh_static = true;
		}
		if !grab.held && self.handling.held_instance().is_some() {
			self.handling.throw(hand, instances, &mut self.dynamics);
		}
		self.moved |= self.handling.carry(hand, instances, field, &self.dynamics, &mut self.imprints, dt);

		let report = self.dynamics.step(instances, field, dt, &mut self.imprints);
		self.moved |= report.moved;
		self.refresh_static |= report.settled;
	}

	/// Scripted presets: lifts `instance` as if the player had grabbed it.
	pub fn script_take(&mut self, rocks: &RockField, instance: usize) {
		self.handling.take(instance, &rocks.instances, &mut self.dynamics, &mut self.imprints);
		self.refresh_static = true;
	}

	/// Scripted presets: throws the held rock.
	pub fn script_throw(&mut self, rocks: &RockField, hand: Hand) {
		self.handling.throw(hand, &rocks.instances, &mut self.dynamics);
	}

	/// The frame's sand requests and, when something moved, the instances to upload.
	pub fn take_frame(&mut self, rocks: &RockField) -> (RockSandFrame, Option<RockUpload>) {
		let held = self.handling.held_instance();
		let sites = rocks
			.instances
			.iter()
			.enumerate()
			.map(|(instance, rock)| RockSite {
				instance,
				center: rock.center,
				radius: rock.radius,
				at_rest: held != Some(instance) && !self.dynamics.is_moving(instance),
			})
			.collect();
		let sand = RockSandFrame { sites, imprints: std::mem::take(&mut self.imprints) };

		let upload = (self.moved || self.refresh_static).then(|| RockUpload {
			instances: rocks.instances.clone(),
			refresh_static: self.refresh_static,
		});
		self.moved = false;
		self.refresh_static = false;
		(sand, upload)
	}
}
