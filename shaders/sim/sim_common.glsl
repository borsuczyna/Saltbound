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

// T: r = sand height, g = moisture, b = disturbance, a = bedrock height.
vec4 loadT(ivec2 cell) {
	return imageLoad(iTsrc, clampCell(cell));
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
