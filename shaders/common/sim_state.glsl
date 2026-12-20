// Read access to the simulated water and surf for everything drawn after the simulation
// (water, terrain, rocks, GI, audio). All lookups take uv of the simulated square
// (uv = xz / G.sim.x + 0.5) and sample bilinearly.
//
//   simWaterState(uv)  x depth, y/z face velocities, w effective bed (solver state)
//   simDrawn(uv)       x level, y depth of the drawn surface with the faces of the fronts
//                      (negative depth inside exposed stones)
//   simWaterDepth(uv)  depth of the drawn surface, never negative
//   simWaterLevel(uv)  level of the drawn surface
//   simFlow(uv)        xy velocity, z breaking, w rate of rise
//   simSurfSlope(uv)   xy slope of the drawn surface, z roller intensity, w propagation speed
//   simFoam(uv)        x foam, y entrained air, z turbidity (stirred-up sand), w wet line on solids
//   simDamp(uv)        how wet the stones are that water ran over (1 + film while running, 0 dry)
#ifndef SIM_STATE_GLSL
#define SIM_STATE_GLSL

#include "sim_images.glsl"

vec4 simWaterState(vec2 uv) {
	return textureLod(uSimRgba32[simRead(RGBA32_WATER, PAIR_WATER)], uv, 0.0);
}

vec2 simDrawn(vec2 uv) {
	return textureLod(uSimRg32[RG32_SURFACE], uv, 0.0).xy;
}

vec2 simDrawnLod(vec2 uv, float lod) {
	return textureLod(uSimRg32[RG32_SURFACE], uv, lod).xy;
}

float simWaterDepth(vec2 uv) {
	return max(simDrawn(uv).y, 0.0);
}

float simWaterLevel(vec2 uv) {
	return simDrawn(uv).x;
}

vec4 simFlow(vec2 uv) {
	return textureLod(uSimRgba16[RGBA16_FLOW], uv, 0.0);
}

vec4 simSurfSlope(vec2 uv) {
	return textureLod(uSimRgba16[RGBA16_SLOPE], uv, 0.0);
}

vec4 simFoam(vec2 uv) {
	return textureLod(uSimRgba16[simRead(RGBA16_FOAM, PAIR_FOAM)], uv, 0.0);
}

float simDamp(vec2 uv) {
	return textureLod(uSimR32[simRead(R32_DAMP, PAIR_DAMP)], uv, 0.0).x;
}

// Water film left on the sand after the swash drained, 0..1.
float simSandFilm(vec2 uv) {
	return simSandState(uv).y;
}

// Column of suspended sand (m) equivalent to the stirred-up sand of the surf, for the light
// extinction of the old sediment model (sunlightThroughWater, waterExtinction).
float simSediment(vec2 uv) {
	return simFoam(uv).z * 0.0625 * sqrt(max(simWaterDepth(uv), 0.02));
}

#endif
