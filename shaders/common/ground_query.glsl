// What the sand and the water look like at a point, for the probes of the body physics
// (shaders/physics/*). The signatures are a contract between the sim port and the bodies
// port, see docs/swash_port.md; the sim port replaces the bodies of these functions when the
// sand and water state change, never their signatures.
#ifndef GROUND_QUERY_GLSL
#define GROUND_QUERY_GLSL

#include "bindings.glsl"
#include "sand_detail.glsl"
#include "sim_state.glsl"

vec2 groundUv(vec2 worldXZ) {
	return worldXZ / G.sim.x + 0.5;
}

// Visible sand surface including the fine relief, m.
float groundSandHeight(vec2 worldXZ) {
	return sandSurfaceHeight(worldXZ);
}

// d height / dx, d height / dz of the visible sand surface.
vec2 groundSandGradient(vec2 worldXZ) {
	return sandSurfaceSlope(worldXZ);
}

// x moisture 0..1, y film 0..1, z ripple amplitude 0..1, w packing -1 (stamped) .. 1 (poured).
vec4 groundSandState(vec2 worldXZ) {
	vec4 terrain = textureLod(uT, groundUv(worldXZ), 0.0);

	return vec4(terrain.g, 0.0, 0.0, terrain.b * 2.0 - 1.0);
}

// x depth m, y velocity x m/s, z velocity z m/s, w water surface height m: the drawn surface
// (with the faces of the fronts) and the cell-centred velocity of the solver.
vec4 groundWater(vec2 worldXZ) {
	vec2 uv = groundUv(worldXZ);
	vec2 drawn = simDrawn(uv);
	vec2 velocity = simFlow(uv).xy;

	return vec4(max(drawn.y, 0.0), velocity, drawn.x);
}

// d surface / dx, d surface / dz of the drawn surface.
vec2 groundWaterSlope(vec2 worldXZ) {
	return simSurfSlope(groundUv(worldXZ)).xy;
}

#endif
