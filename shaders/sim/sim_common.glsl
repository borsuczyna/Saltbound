// Shared helpers for the sand / water simulation compute shaders.
//
// Contract:
//   - Include AFTER nothing: this file pulls in bindings.glsl itself.
//   - Grid is N x N cells (N = G.sim.y), cell size G.sim.z, domain size G.sim.x.
//   - Cell (i, j) has world centre ((i, j) + 0.5) * dx - 0.5 * size  (world X, Z).
//   - All sim shaders use an 8x8 workgroup and must bounds-check with cellInBounds().
//   - Neighbour loads clamp to the domain edge (clamp-to-edge).
#ifndef SIM_COMMON_GLSL
#define SIM_COMMON_GLSL

#include "bindings.glsl"
#include "sim_state.glsl"
#include "sand_tiles.glsl"

const float GRAV = 9.81;

// Neighbour tables: edge neighbours first (-x, +x, -z, +z), then diagonals.
const ivec2 EDGE_OFFSETS[4] = ivec2[4](ivec2(-1, 0), ivec2(1, 0), ivec2(0, -1), ivec2(0, 1));

// ---- Grid addressing -------------------------------------------------------

int gridSize() {
	return int(G.sim.y + 0.5);
}

float cellSize() {
	return G.sim.z;
}

bool cellInBounds(ivec2 cell) {
	int size = gridSize();
	return cell.x >= 0 && cell.y >= 0 && cell.x < size && cell.y < size;
}

ivec2 clampCell(ivec2 cell) {
	return clamp(cell, ivec2(0), ivec2(gridSize() - 1));
}

vec2 cellToWorld(ivec2 cell) {
	return (vec2(cell) + 0.5) * cellSize() - 0.5 * G.sim.x;
}

// Continuous cell coordinates (cell centres at integers).
vec2 worldToCell(vec2 worldXZ) {
	return (worldXZ + 0.5 * G.sim.x) / cellSize() - 0.5;
}

vec2 cellToUv(ivec2 cell) {
	return (vec2(cell) + 0.5) / G.sim.y;
}

// ---- State loads (clamp-to-edge) -------------------------------------------

// The main sand grid (shaders/sim/sand_grid) at a cell, as the detail passes read it:
// r = sand height, g = moisture, b = looseness (0 grown or packed .. 1 poured), a = floor that is
// not dug through. Only valid after the sand step of the frame (the parity of G.simGrid).
vec4 loadT(ivec2 cell) {
	ivec2 c = clampCell(cell);
	float height = imageLoad(iSimR32[simSandSlot()], c).x;
	vec4 state = imageLoad(iSimRgba16[simRead(RGBA16_SAND_STATE, PAIR_SAND_STATE)], c);

	return vec4(height, state.x, clamp(state.w, 0.0, 1.0), simSandFloor(cellToUv(c)));
}

// Sets the height of a cell of the main grid from outside its passes (the detail window, particles):
// into both halves of the height pair, so that a sleeping tile stays the same in both, and wakes the
// tile, so that the sand settles around what was changed.
void storeSandHeight(ivec2 cell, float height) {
	imageStore(iSimR32[R32_SAND], cell, vec4(height));
	imageStore(iSimR32[R32_SAND + 1], cell, vec4(height));
	sandWakeTile(cell, gridSize());
}

// Water at the centre of a sand cell: r = depth, g = velocity x, b = velocity z.
vec4 loadW(ivec2 cell) {
	vec4 state = simWaterState((vec2(clampCell(cell)) + 0.5) / float(gridSize()));
	return vec4(state.xyz, 0.0);
}

// ---- Sand physics ----------------------------------------------------------

// Cohesion from capillary water: 0 when dry, peaks when damp, falls off when saturated.
float dampCohesion(float moisture) {
	return smoothstep(0.03, 0.30, moisture) * (1.0 - smoothstep(0.55, 0.95, moisture));
}

// Tangent of the angle of repose. Dry ~32 deg, damp up to ~55 deg, saturated ~24 deg.
float reposeTangent(float moisture, float waterDepth) {
	float effectiveMoisture = waterDepth > 0.02 ? 1.0 : moisture;
	float cohesion = dampCohesion(effectiveMoisture);
	float saturated = smoothstep(0.75, 1.0, effectiveMoisture);

	return 0.62 + 0.80 * cohesion - 0.17 * saturated;
}

#endif
