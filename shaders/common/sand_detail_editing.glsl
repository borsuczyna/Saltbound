// Sand detail editing: shared contract of the detail stamps and the detail relaxation.
//
// Auxiliary channels of iSandDetailAux (rgba8, one texel per detail texel):
//   r = fresh moisture: damp sand exposed by digging or squeezed up by a foot (0 dry .. 1 wet).
//       Deeper digs accumulate more (see sand_detail_stamp.comp).
//   g = compaction: pressed sand (footprints, rock contact). Holds steep walls, keeps prints crisp.
//   b = loose: freshly moved, uncompacted sand (deposits, rims, berms, avalanche run-out).
//       Ignores the beach moisture of the sim cell, so it slumps to the dry angle of repose.
//   a = reserved.
// Any of r, g, b marks the surface as edited: the procedural ripple relief is suppressed there.
//
// Activity: the detail window is split into ACTIVITY_TILE x ACTIVITY_TILE texel tiles. Each tile
// has a countdown of frames in the left half of iSandDetailActivity (toroidal like the detail
// grid) and an "edited" flag in the right half (see sandDetailEditedAt()). Only tiles
// with a positive countdown are relaxed, so idle sand costs nothing. Every pass that changes the
// detail heights should call sandDetailMarkActive() for the changed texels (cheap: once per
// workgroup is enough when the group stays inside one tile).
//
// Work buffer (binding 103): indirect dispatch arguments over the active tile list, the tile list
// itself and per-frame scratch sums of the stamps (fixed point, see DETAIL_HEIGHT_UNITS).
#ifndef SAND_DETAIL_EDITING_GLSL
#define SAND_DETAIL_EDITING_GLSL

#include "sand_detail.glsl"

const int ACTIVITY_TILE = 16;
// Frames a tile stays active after a stamp touched it, and after relaxation last moved sand in it.
const uint STAMP_ACTIVE_FRAMES = 45u;
const uint RELAX_ACTIVE_FRAMES = 20u;

// Fixed point used by the stamp scratch sums: units per metre of detail texel height.
const float DETAIL_HEIGHT_UNITS = 2.0e5;
// Fixed point of the redistribution weights.
const float DETAIL_WEIGHT_UNITS = 4096.0;

// Scratch layout: STAMP_SLOT_WORDS words per stamp slot, then the inventory totals.
const int STAMP_SLOT_COUNT = 16;
const int STAMP_SLOT_WORDS = 4;
const int SLOT_REMOVED = 0;     // lowered sand, DETAIL_HEIGHT_UNITS per texel
const int SLOT_WEIGHT = 1;      // sum of redistribution weights, DETAIL_WEIGHT_UNITS
const int SLOT_CONTACT = 2;     // rock body: deepest reach of the body below the detail surface
                                // + 1 m, DETAIL_HEIGHT_UNITS (0 = the body covers no texel)
const int SCRATCH_DUG = STAMP_SLOT_COUNT * STAMP_SLOT_WORDS;        // to the inventory (uCnt.c[0])
const int SCRATCH_DEPOSITED = SCRATCH_DUG + 1;                      // from the inventory (uCnt.c[1])
const int SCRATCH_WORDS = SCRATCH_DEPOSITED + 1;

layout(set = 0, binding = 103, std430) buffer SandDetailWork {
	uint dispatchX;     // VkDispatchIndirectCommand over the active tile list
	uint dispatchY;
	uint dispatchZ;
	uint reserved;
	uint scratch[SCRATCH_WORDS];
	uint tiles[];       // packed global tile coordinates (x | z << 16)
} uDetailWork;

// ---- Tiles ---------------------------------------------------------------------------------

int activityTilesPerSide() {
	return detailSize() / ACTIVITY_TILE;
}

ivec2 activityTileOf(ivec2 globalTexel) {
	return globalTexel / ACTIVITY_TILE;
}

ivec2 activityTileSlot(ivec2 globalTile) {
	return globalTile & ivec2(activityTilesPerSide() - 1);
}

uint packTile(ivec2 globalTile) {
	return uint(globalTile.x) | (uint(globalTile.y) << 16);
}

ivec2 unpackTile(uint packed) {
	return ivec2(int(packed & 0xffffu), int(packed >> 16));
}

// Slot of the tile's "edited" flag: the right half of the activity image. The flag stays set
// while the slot is in use, so renderers know where the detail differs from the smooth surface.
ivec2 editedTileSlot(ivec2 globalTile) {
	return activityTileSlot(globalTile) + ivec2(activityTilesPerSide(), 0);
}

void sandDetailMarkTileActive(ivec2 globalTile, uint frames) {
	imageAtomicMax(iSandDetailActivity, activityTileSlot(globalTile), frames);
	imageStore(iSandDetailActivity, editedTileSlot(globalTile), uvec4(1u));
}

// True when the tile containing a world position was ever edited (stamps, relaxation, clumps,
// particles: everything that calls sandDetailMarkActive).
bool sandDetailEditedAt(vec2 worldXZ) {
	return imageLoad(iSandDetailActivity, editedTileSlot(activityTileOf(detailTexelAt(worldXZ)))).r != 0u;
}

// Partners of a texel in the relaxation pairs where it is the second member. A pair belongs to the
// tile of its first member (see sand_detail_relax.comp), so these tiles must relax too.
const ivec2 PAIR_OWNER_OFFSETS[4] = ivec2[4](ivec2(-1, 0), ivec2(0, -1), ivec2(-1, -1), ivec2(-1, 1));

// Marks the tile of a changed texel and the neighbour tiles owning relaxation pairs through it.
void sandDetailMarkActive(ivec2 globalTexel, uint frames) {
	ivec2 tile = activityTileOf(globalTexel);
	sandDetailMarkTileActive(tile, frames);

	for (int index = 0; index < 4; index++) {
		ivec2 ownerTile = activityTileOf(globalTexel + PAIR_OWNER_OFFSETS[index]);
		if (ownerTile != tile) {
			sandDetailMarkTileActive(ownerTile, frames);
		}
	}
}

// Marks every tile overlapped by a texel rectangle [first, first + size) plus the pair owners
// along its -x / -z / +z borders. Used once per workgroup by passes that edit whole blocks.
void sandDetailMarkBlockActive(ivec2 firstTexel, ivec2 size, uint frames) {
	ivec2 firstTile = activityTileOf(firstTexel - ivec2(1));
	ivec2 lastTile = activityTileOf(firstTexel + size);
	for (int tileZ = firstTile.y; tileZ <= lastTile.y; tileZ++) {
		for (int tileX = firstTile.x; tileX <= lastTile.x; tileX++) {
			sandDetailMarkTileActive(ivec2(tileX, tileZ), frames);
		}
	}
}

// ---- Detail texel state ----------------------------------------------------------------------

float loadDetailHeight(ivec2 globalTexel) {
	return imageLoad(iSandDetail, detailSlot(globalTexel)).r;
}

void storeDetailHeight(ivec2 globalTexel, float height) {
	imageStore(iSandDetail, detailSlot(globalTexel), vec4(height));
}

vec4 loadDetailAux(ivec2 globalTexel) {
	return imageLoad(iSandDetailAux, detailSlot(globalTexel));
}

void storeDetailAux(ivec2 globalTexel, vec4 aux) {
	imageStore(iSandDetailAux, detailSlot(globalTexel), clamp(aux, 0.0, 1.0));
}

ivec2 detailTexelCell(ivec2 globalTexel) {
	return globalTexel / DETAIL_TEXELS_PER_CELL;
}

// World area of one detail texel (m^2).
float detailTexelArea() {
	return detailTexelSize() * detailTexelSize();
}

// ---- Granular strength -----------------------------------------------------------------------

const float DRY_REPOSE_TANGENT = 0.65;        // ~33 degrees
const float COHESIVE_REPOSE_TANGENT = 2.75;   // ~70 degrees: damp or pressed cut walls stand
const float SUBMERGED_REPOSE_TANGENT = 0.58;  // ~30 degrees under standing water
const float SUBMERGED_DEPTH_FOR_REPOSE = 0.02;

// Effective moisture of a detail texel: loose sand only carries its own fresh moisture, settled
// sand also the moisture of the beach (sim cell).
float detailMoisture(vec4 aux, float cellMoisture) {
	return max(aux.r, cellMoisture * (1.0 - aux.b));
}

// 0 = cohesionless dry sand, 1 = damp or compacted sand that holds near-vertical walls.
float detailStrength(vec4 aux, float cellMoisture) {
	float capillary = smoothstep(0.12, 0.4, detailMoisture(aux, cellMoisture));

	return max(capillary, aux.g);
}

// Tangent of the critical slope between two texels. Symmetric in its arguments: the face between
// a cut wall and its lip is as strong as the stronger side (the cut face is the damp interior).
float detailPairReposeTangent(float strengthA, float strengthB, float waterDepth, float compactionA, float compactionB) {
	if (waterDepth > SUBMERGED_DEPTH_FOR_REPOSE) {
		return mix(SUBMERGED_REPOSE_TANGENT, 1.2, max(compactionA, compactionB));
	}

	return mix(DRY_REPOSE_TANGENT, COHESIVE_REPOSE_TANGENT, max(strengthA, strengthB));
}

#endif
