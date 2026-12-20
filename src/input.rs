//! Keyboard and mouse state collected from window events.

use std::collections::HashSet;

use glam::Vec2;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

#[derive(Default)]
pub struct Input {
	held: HashSet<KeyCode>,
	pressed: HashSet<KeyCode>,
	buttons: HashSet<MouseButton>,
	pub mouse_delta: Vec2,
	pub wheel: f32,
}

impl Input {
	pub fn key_down(&mut self, key: KeyCode) {
		if self.held.insert(key) {
			self.pressed.insert(key);
		}
	}

	pub fn key_up(&mut self, key: KeyCode) {
		self.held.remove(&key);
	}

	pub fn button(&mut self, button: MouseButton, down: bool) {
		if down {
			self.buttons.insert(button);
		} else {
			self.buttons.remove(&button);
		}
	}

	pub fn held(&self, key: KeyCode) -> bool {
		self.held.contains(&key)
	}

	/// True once per physical key press.
	pub fn just_pressed(&self, key: KeyCode) -> bool {
		self.pressed.contains(&key)
	}

	pub fn mouse_held(&self, button: MouseButton) -> bool {
		self.buttons.contains(&button)
	}

	/// Clears per-frame edge state; call at the end of each frame.
	pub fn end_frame(&mut self) {
		self.pressed.clear();
		self.mouse_delta = Vec2::ZERO;
		self.wheel = 0.0;
	}

	pub fn clear_held(&mut self) {
		self.held.clear();
		self.buttons.clear();
	}
}
