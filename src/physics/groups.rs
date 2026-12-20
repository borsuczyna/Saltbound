// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/groups.ts

//! Collision groups: who meets whom.

use rapier3d::geometry::{Group, InteractionGroups, InteractionTestMode};

const FIXED: Group = Group::GROUP_1;
const HEAVY: Group = Group::GROUP_2;
const LIGHT: Group = Group::GROUP_3;
const HELD: Group = Group::GROUP_4;
const VISITOR: Group = Group::GROUP_5;
const FEELER: Group = Group::GROUP_6;
const DEBRIS: Group = Group::GROUP_7;

const fn pack(member: Group, meets: Group) -> InteractionGroups {
	InteractionGroups::new(member, meets, InteractionTestMode::And)
}

/// Scenery that never moves.
pub const FIXED_BODY: InteractionGroups = pack(FIXED, Group::ALL);
/// Stones too heavy to be kicked aside; they block the visitor.
pub const HEAVY_BODY: InteractionGroups = pack(HEAVY, FIXED.union(HEAVY).union(LIGHT).union(HELD).union(FEELER).union(DEBRIS));
pub const LIGHT_BODY: InteractionGroups =
	pack(LIGHT, FIXED.union(HEAVY).union(LIGHT).union(HELD).union(VISITOR).union(FEELER));
/// Pieces of a plant that fell apart (stems with leaves, clumps of blades): kicked aside like light
/// bodies, struck by stones, but they pass through each other and through other light litter, so
/// the pieces of one plant, which start entangled, never push each other apart.
pub const DEBRIS_BODY: InteractionGroups = pack(DEBRIS, FIXED.union(HEAVY).union(HELD).union(VISITOR).union(FEELER));
/// Carried or just thrown: ignores the person who holds it.
pub const HELD_BODY: InteractionGroups = pack(HELD, FIXED.union(HEAVY).union(LIGHT).union(FEELER).union(DEBRIS));
/// Moving capsule that light things bounce off.
pub const VISITOR_SHELL: InteractionGroups = pack(VISITOR, LIGHT.union(DEBRIS));
/// Query that finds what stops the visitor.
pub const FEELER_QUERY: InteractionGroups = pack(FEELER, FIXED.union(HEAVY));
/// Pointer rays: everything that can be seen.
pub const PICK_QUERY: InteractionGroups = pack(FEELER, FIXED.union(HEAVY).union(LIGHT).union(HELD).union(DEBRIS));

/// Bodies below this mass are pushed aside instead of blocking the visitor, kg.
pub const LIGHT_MASS: f64 = 3.0;
