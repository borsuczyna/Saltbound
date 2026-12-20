//! When and where the rocks are ray-marched into the sun shadow map.
//!
//! Marching every rock's distance field into a whole layer is expensive, while the rocks lie
//! still almost all the time. So the rock layers keep what they hold:
//! - the rocks get their own projection (`ROCK_SNAPPING`), which snaps in coarser steps than the
//!   plants' and so changes far less often,
//! - a rock that moved is redrawn only inside the footprint it left and the one it took (scissor),
//! - when the projection changes, the new one is built in the second rock layer, one band of rows
//!   per frame, while the finished layer keeps being sampled; then the two swap.
//! Every frame `plan` turns this into a few draw jobs; the frame state tells the samplers
//! (sun_shadow.glsl) which layer and projection hold the finished rock shadow.

use glam::{Mat4, Vec3};

use super::shadow_fit::{FitSnapping, ShadowFit};
use crate::renderer::rocks::RockBounds;

/// Layers of the shadow map that hold rocks (layer 0 holds the plants).
pub const ROCK_LAYERS: [u32; 2] = [1, 2];
/// Rock projection: steps of 128 texels, the sun in steps of 1/512.
pub const ROCK_SNAPPING: FitSnapping = FitSnapping { texels: 128.0, sun_steps: 512.0 };
/// A new projection is built over this many frames.
const REBUILD_BANDS: u32 = 8;
/// More moved footprints than this are merged into one rectangle.
const MAX_REGIONS: usize = 16;
/// Texels added around a footprint (filtering, rounding).
const REGION_MARGIN: f32 = 2.0;

/// Half-open rectangle of shadow map texels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TexelRect {
	pub x0: u32,
	pub y0: u32,
	pub x1: u32,
	pub y1: u32,
}

impl TexelRect {
	fn full(resolution: u32) -> Self {
		Self { x0: 0, y0: 0, x1: resolution, y1: resolution }
	}

	fn union(self, other: Self) -> Self {
		Self { x0: self.x0.min(other.x0), y0: self.y0.min(other.y0), x1: self.x1.max(other.x1), y1: self.y1.max(other.y1) }
	}

	/// The part within rows `y0..y1`, if any.
	fn rows(self, y0: u32, y1: u32) -> Option<Self> {
		let clipped = Self { y0: self.y0.max(y0), y1: self.y1.min(y1), ..self };
		(clipped.y0 < clipped.y1).then_some(clipped)
	}
}

/// Draw the rocks into `layer` with `view_proj`, inside each rectangle (cleared first).
#[derive(Debug)]
pub struct RockShadowJob {
	pub layer: u32,
	pub view_proj: Mat4,
	pub rects: Vec<TexelRect>,
}

#[derive(Clone, Copy)]
struct DrawnLayer {
	layer: u32,
	fit: ShadowFit,
}

impl DrawnLayer {
	fn job(&self, rects: Vec<TexelRect>) -> RockShadowJob {
		RockShadowJob { layer: self.layer, view_proj: self.fit.view_proj, rects }
	}
}

struct Rebuild {
	target: DrawnLayer,
	bands_done: u32,
}

#[derive(Default)]
pub struct RockShadowLayers {
	/// The finished layer the samplers read.
	front: Option<DrawnLayer>,
	/// A new projection being built in the other layer.
	rebuild: Option<Rebuild>,
	/// Footprints of rocks that moved since the last plan.
	moved: Vec<RockBounds>,
}

impl RockShadowLayers {
	/// Everything is drawn again (rocks replaced, shadow map recreated, layer switched off).
	pub fn invalidate(&mut self) {
		*self = Self::default();
	}

	/// Rocks moved: their old and new footprints are redrawn with the next plan.
	pub fn rocks_moved(&mut self, bounds: &[RockBounds]) {
		if self.front.is_some() {
			self.moved.extend_from_slice(bounds);
		}
	}

	/// Layer and projection of the finished rock shadow, after this frame's jobs.
	pub fn front(&self) -> Option<(u32, Mat4)> {
		self.front.map(|drawn| (drawn.layer, drawn.fit.view_proj))
	}

	/// This frame's draws for the projection `wanted`.
	pub fn plan(&mut self, wanted: ShadowFit, resolution: u32) -> Vec<RockShadowJob> {
		let Some(front) = self.front else {
			let drawn = DrawnLayer { layer: ROCK_LAYERS[0], fit: wanted };
			*self = Self { front: Some(drawn), ..Self::default() };
			return vec![drawn.job(vec![TexelRect::full(resolution)])];
		};

		let mut jobs = Vec::new();
		let moved = std::mem::take(&mut self.moved);
		if !moved.is_empty() {
			let rects = footprints(&moved, &front.fit, resolution);
			if !rects.is_empty() {
				jobs.push(front.job(rects));
			}
			// The bands of a rebuild drawn so far must show the rocks where they are now as well.
			if let Some(rebuild) = &self.rebuild {
				let drawn_rows = band_start(rebuild.bands_done, resolution);
				let rects: Vec<_> = footprints(&moved, &rebuild.target.fit, resolution)
					.into_iter()
					.filter_map(|rect| rect.rows(0, drawn_rows))
					.collect();
				if !rects.is_empty() {
					jobs.push(rebuild.target.job(rects));
				}
			}
		}

		if self.rebuild.is_none() && front.fit != wanted {
			let layer = if front.layer == ROCK_LAYERS[0] { ROCK_LAYERS[1] } else { ROCK_LAYERS[0] };
			self.rebuild = Some(Rebuild { target: DrawnLayer { layer, fit: wanted }, bands_done: 0 });
		}
		if let Some(rebuild) = &mut self.rebuild {
			let band = TexelRect {
				y0: band_start(rebuild.bands_done, resolution),
				y1: band_start(rebuild.bands_done + 1, resolution),
				..TexelRect::full(resolution)
			};
			jobs.push(rebuild.target.job(vec![band]));
			rebuild.bands_done += 1;
			if rebuild.bands_done == REBUILD_BANDS {
				self.front = Some(rebuild.target);
				self.rebuild = None;
			}
		}
		jobs
	}
}

/// First row of band `band` of a rebuild.
fn band_start(band: u32, resolution: u32) -> u32 {
	(resolution.div_ceil(REBUILD_BANDS) * band).min(resolution)
}

/// Texel rectangles covering the spheres seen along the sun (orthographic: discs).
fn footprints(bounds: &[RockBounds], fit: &ShadowFit, resolution: u32) -> Vec<TexelRect> {
	let size = resolution as f32;
	let mut rects: Vec<TexelRect> = bounds
		.iter()
		.filter_map(|sphere| {
			let clip = fit.view_proj.project_point3(sphere.center);
			let centre = (Vec3::new(clip.x, clip.y, 0.0) * 0.5 + 0.5) * size;
			let reach = sphere.radius / fit.texel + REGION_MARGIN;
			let lower = (centre - reach).floor().max(Vec3::ZERO);
			let upper = (centre + reach).ceil().min(Vec3::splat(size));
			(lower.x < upper.x && lower.y < upper.y).then_some(TexelRect {
				x0: lower.x as u32,
				y0: lower.y as u32,
				x1: upper.x as u32,
				y1: upper.y as u32,
			})
		})
		.collect();

	if rects.len() > MAX_REGIONS {
		let merged = rects.iter().copied().reduce(TexelRect::union).unwrap();
		rects = vec![merged];
	}
	rects
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::renderer::flora::shadow_fit::fit_shadow;

	const RESOLUTION: u32 = 1024;

	fn fit_at(camera: Vec3) -> ShadowFit {
		let sun = Vec3::new(0.3, 0.8, -0.2).normalize();
		fit_shadow(camera, Vec3::X, sun, 64.0, RESOLUTION, ROCK_SNAPPING)
	}

	#[test]
	fn the_first_frame_draws_everything_then_nothing_while_rocks_rest() {
		let mut layers = RockShadowLayers::default();
		let jobs = layers.plan(fit_at(Vec3::ZERO), RESOLUTION);
		assert_eq!(jobs.len(), 1);
		assert_eq!(jobs[0].rects, vec![TexelRect::full(RESOLUTION)]);
		assert!(layers.plan(fit_at(Vec3::ZERO), RESOLUTION).is_empty());
	}

	#[test]
	fn a_moved_rock_redraws_a_small_region() {
		let mut layers = RockShadowLayers::default();
		layers.plan(fit_at(Vec3::ZERO), RESOLUTION);
		let rock = RockBounds { center: Vec3::new(1.0, 0.0, 2.0), radius: 0.3 };
		layers.rocks_moved(&[rock]);
		let jobs = layers.plan(fit_at(Vec3::ZERO), RESOLUTION);
		assert_eq!(jobs.len(), 1);
		let rect = jobs[0].rects[0];
		assert!(rect.x1 - rect.x0 < 30 && rect.y1 - rect.y0 < 30);
	}

	#[test]
	fn a_new_projection_is_built_in_bands_then_swapped() {
		let mut layers = RockShadowLayers::default();
		layers.plan(fit_at(Vec3::ZERO), RESOLUTION);
		let moved = fit_at(Vec3::new(40.0, 0.0, 0.0));
		for band in 0..REBUILD_BANDS {
			assert_eq!(layers.front().unwrap().0, ROCK_LAYERS[0], "band {band}");
			let jobs = layers.plan(moved, RESOLUTION);
			assert_eq!(jobs.len(), 1);
			assert_eq!(jobs[0].layer, ROCK_LAYERS[1]);
		}
		assert_eq!(layers.front(), Some((ROCK_LAYERS[1], moved.view_proj)));
		assert!(layers.plan(moved, RESOLUTION).is_empty());
	}
}
