// Sand detail window: addressing and height reconstruction.
//
// The detail window is a toroidal N_d x N_d grid of ABSOLUTE sand heights (iSandDetail) with
// texel size = sim cell / 8. It covers N_c = N_d / 8 sim cells around the player. Global detail
// texel k (counted from the domain's -X/-Z corner) is stored at slot k mod N_d, so the window can
// scroll without moving data. Sim cell c of the window owns the 8 x 8 texel block 8c .. 8c + 7.
//
// Invariant kept by the sync passes (sand_detail_sync.comp): the mean of every 8 x 8 block equals
// the sim cell height in T. Coarse simulation edits are pushed into the block, detail edits are
// averaged back into the cell, so total sand volume is identical in both representations.
//
// Rendering and physics read the surface through sandSurfaceHeight() / sandSurfaceNormal(),
// which use the detail grid inside the window and fade to the bicubic sim heightfield over the
// last DETAIL_BORDER_CELLS sim cells of the window.
#ifndef SAND_DETAIL_GLSL
#define SAND_DETAIL_GLSL

#include "terrain_height.glsl"

const int DETAIL_TEXELS_PER_CELL = 8;
const float DETAIL_BORDER_CELLS = 2.0;
// Height values stored in the deposit images are fixed point with this many units per metre.
const float DETAIL_DEPOSIT_SCALE = 1.0e6;

// ---- Window description ------------------------------------------------------

bool detailEnabled() {
	return G.detail.w > 0.5;
}

// Texels per side of the detail grid (power of two).
int detailSize() {
	return int(G.detail.w + 0.5);
}

// Sim cells per side covered by the window.
int detailCells() {
	return detailSize() / DETAIL_TEXELS_PER_CELL;
}

float detailTexelSize() {
	return G.detail.z;
}

// Global detail texel index of the window's first texel.
ivec2 detailOriginTexel() {
	return ivec2(G.detail.xy + 0.5);
}

// Sim cell index of the window's first cell.
ivec2 detailOriginCell() {
	return detailOriginTexel() / DETAIL_TEXELS_PER_CELL;
}

// ---- Addressing ---------------------------------------------------------------

// Continuous global detail texel coordinate; texel centres sit at integer + 0.5.
vec2 worldToDetailTexel(vec2 worldXZ) {
	return (worldXZ + 0.5 * G.sim.x) / detailTexelSize();
}

vec2 detailTexelToWorld(ivec2 globalTexel) {
	return (vec2(globalTexel) + 0.5) * detailTexelSize() - 0.5 * G.sim.x;
}

// Global detail texel containing a world position.
ivec2 detailTexelAt(vec2 worldXZ) {
	return ivec2(floor(worldToDetailTexel(worldXZ)));
}

// Storage slot of a global texel (toroidal wrap).
ivec2 detailSlot(ivec2 globalTexel) {
	return globalTexel & ivec2(detailSize() - 1);
}

// Storage slot of a window sim cell in the per-cell sync image (toroidal wrap).
ivec2 detailCellSlot(ivec2 cell) {
	return cell & ivec2(detailCells() - 1);
}

bool detailTexelInWindow(ivec2 globalTexel) {
	ivec2 local = globalTexel - detailOriginTexel();
	return detailEnabled() && all(greaterThanEqual(local, ivec2(0))) && all(lessThan(local, ivec2(detailSize())));
}

bool detailCellInWindow(ivec2 cell) {
	ivec2 local = cell - detailOriginCell();
	return detailEnabled() && all(greaterThanEqual(local, ivec2(0))) && all(lessThan(local, ivec2(detailCells())));
}

// 1 well inside the window, fading to 0 over the outer DETAIL_BORDER_CELLS sim cells.
float detailWeight(vec2 worldXZ) {
	if (!detailEnabled()) {
		return 0.0;
	}

	vec2 local = worldToDetailTexel(worldXZ) - vec2(detailOriginTexel());
	float edgeTexels = min(min(local.x, local.y), min(float(detailSize()) - local.x, float(detailSize()) - local.y));
	float borderTexels = DETAIL_BORDER_CELLS * float(DETAIL_TEXELS_PER_CELL);

	return smoothstep(0.5 * borderTexels, borderTexels, edgeTexels);
}

// ---- Height reconstruction ------------------------------------------------------

// Bilinear detail height (only meaningful where detailWeight() > 0).
float detailHeightLinear(vec2 worldXZ) {
	return texture(uSandDetail, worldToDetailTexel(worldXZ) / G.detail.w).r;
}

// Sand surface height: detail grid inside the window, bicubic sim heightfield outside.
float sandSurfaceHeight(vec2 worldXZ) {
	float weight = detailWeight(worldXZ);
	if (weight >= 1.0) {
		return detailHeightLinear(worldXZ);
	}

	float coarse = sampleBaseHeight(worldXZ).height;
	if (weight <= 0.0) {
		return coarse;
	}

	return mix(coarse, detailHeightLinear(worldXZ), weight);
}

// Surface slope (dh/dx, dh/dz) from central differences one detail texel apart inside the
// window, analytic bicubic slope outside.
vec2 sandSurfaceSlope(vec2 worldXZ) {
	float weight = detailWeight(worldXZ);
	vec2 coarseSlope = weight < 1.0 ? sampleBaseHeight(worldXZ).slope : vec2(0.0);
	if (weight <= 0.0) {
		return coarseSlope;
	}

	float offset = detailTexelSize();
	float left = detailHeightLinear(worldXZ - vec2(offset, 0.0));
	float right = detailHeightLinear(worldXZ + vec2(offset, 0.0));
	float back = detailHeightLinear(worldXZ - vec2(0.0, offset));
	float front = detailHeightLinear(worldXZ + vec2(0.0, offset));
	vec2 detailSlope = vec2(right - left, front - back) / (2.0 * offset);

	return mix(coarseSlope, detailSlope, weight);
}

vec3 sandSurfaceNormal(vec2 worldXZ) {
	vec2 slope = sandSurfaceSlope(worldXZ);

	return normalize(vec3(-slope.x, 1.0, -slope.y));
}

// Detail auxiliary state (fresh moisture, compaction, loose; see sand_detail_editing.glsl); zero outside the window.
vec4 sandDetailAux(vec2 worldXZ) {
	float weight = detailWeight(worldXZ);
	if (weight <= 0.0) {
		return vec4(0.0);
	}

	return texture(uSandDetailAux, worldToDetailTexel(worldXZ) / G.detail.w) * weight;
}

#endif
