//! Body physics, ported from swash (https://github.com/Zicore/swash, MIT, Copyright (c) 2026
//! Zicore): rocks and the player in the world of sand and water. Rapier solves body against body;
//! sand contact, water forces, the carrying arm and the player's capsule follow swash, with sand
//! and water known only through point and ray probes answered by the GPU (`probe_gpu`).
//!
//! - `engine`: the rigid body world (swash `Engine.ts`),
//! - `rigid`, `hull`, `capsule_shape`, `math`, `groups`, `rapier_glue`: bodies, their shapes (convex
//!   hulls, or capsules along sticks and branches) and the solver glue,
//! - `sand_contact`, `water_forces`, `splash`, `events`: what sand and water do to bodies,
//! - `ground`, `lookup`, `probe_port`, `probe_gpu`: what the CPU knows about sand and water,
//! - `carry`, `visitor`: the hands and the player's capsule,
//! - `wading`: what the water does to the player (drag, buoyancy, footing),
//! - `rock_bodies`: the rock field of the island as bodies (swash `Physics.ts`),
//! - `obstacles`: fixed obstacles that are not rocks (palm trunks).

pub mod capsule_shape;
pub mod carry;
pub mod engine;
pub mod events;
pub mod ground;
pub mod grip;
pub mod groups;
pub mod hull;
pub mod lookup;
pub mod obstacles;
pub mod probe_gpu;
pub mod math;
pub mod probe_port;
pub mod rapier_glue;
pub mod rigid;
pub mod rock_bodies;
pub mod sand_contact;
pub mod splash;
pub mod visitor;
pub mod wading;
pub mod water_forces;

/// m/s^2, as in swash.
pub const GRAVITY: f64 = 9.81;
