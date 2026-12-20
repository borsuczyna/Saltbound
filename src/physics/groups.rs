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

const fn pack(member: Group, meets: Group) -> InteractionGroups {
	InteractionGroups::new(member, meets, InteractionTestMode::And)
}

/// Scenery that never moves.
pub const FIXED_BODY: InteractionGroups = pack(FIXED, Group::ALL);
/// Stones too heavy to be kicked aside; they block the visitor.
pub const HEAVY_BODY: InteractionGroups = pack(HEAVY, FIXED.union(HEAVY).union(LIGHT).union(HELD).union(FEELER));
pub const LIGHT_BODY: InteractionGroups =
	pack(LIGHT, FIXED.union(HEAVY).union(LIGHT).union(HELD).union(VISITOR).union(FEELER));
/// Carried or just thrown: ignores the person who holds it.
pub const HELD_BODY: InteractionGroups = pack(HELD, FIXED.union(HEAVY).union(LIGHT).union(FEELER));
/// Moving capsule that light things bounce off.
pub const VISITOR_SHELL: InteractionGroups = pack(VISITOR, LIGHT);
/// Query that finds what stops the visitor.
pub const FEELER_QUERY: InteractionGroups = pack(FEELER, FIXED.union(HEAVY));
/// Pointer rays: everything that can be seen.
pub const PICK_QUERY: InteractionGroups = pack(FEELER, FIXED.union(HEAVY).union(LIGHT).union(HELD));

/// Bodies below this mass are pushed aside instead of blocking the visitor, kg.
pub const LIGHT_MASS: f64 = 3.0;
