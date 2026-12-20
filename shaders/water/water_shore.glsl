// Shoreline-specific water attributes: per-pixel surface height, one-sided shallow slopes,
// flow-advected foam structures and the thin-film edge coverage.
// Include after water_surface.glsl (needs waterSurfaceNormal, waterSlopeFromNormal, waterFbm).
#ifndef WATER_SHORE_GLSL
#define WATER_SHORE_GLSL

#include "water_surface.glsl"

const float SHORE_FILM_START = 0.0012;     // depth (m) where the film begins to cover the bed
const float SHORE_FILM_FULL = 0.010;       // depth (m) where the film is fully formed
const float SHORE_DEPTH_BIAS = 0.0025;     // lifts the film above the sand to avoid z-fighting

// ---- Per-pixel height ----------------------------------------------------------------------

// Surface elevation straight from the sim textures (bilinear, sub-cell accurate).
float shoreSurfaceHeight(vec2 uv) {
	return waterSimSurface(uv) + SHORE_DEPTH_BIAS;
}

// ---- Slope --------------------------------------------------------------------------------

// Surface elevation of a neighbour; dry neighbours take the centre value so the contact line
// does not produce a cliff-like slope.
float shoreNeighbourSurface(vec2 uv, float centreSurface) {
	float depth = waterSimDepth(uv);
	float wet = smoothstep(0.0, 0.01, depth);
	return mix(centreSurface, waterSimSurface(uv), wet);
}

// Smoothed one-sided slope of the simulated surface, 2-cell stencil.
vec2 shoreSimSlope(vec2 uv) {
	float step = 1.5 * G.sim.z / G.sim.x;
	float centre = waterSimSurface(uv);
	float east = shoreNeighbourSurface(uv + vec2(step, 0.0), centre);
	float west = shoreNeighbourSurface(uv - vec2(step, 0.0), centre);
	float north = shoreNeighbourSurface(uv + vec2(0.0, step), centre);
	float south = shoreNeighbourSurface(uv - vec2(0.0, step), centre);
	return clamp(vec2(east - west, north - south) / (2.0 * 1.5 * G.sim.z), vec2(-1.0), vec2(1.0));
}

vec3 shoreSurfaceNormal(vec2 xz, vec2 uv, float distanceToCamera, float simWeight, float depth) {
	if (simWeight <= 0.0) {
		return waterSurfaceNormal(xz, uv, distanceToCamera, 0.0, depth);
	}

	vec2 oceanSlope = waterSlopeFromNormal(waterSurfaceNormal(xz, uv, distanceToCamera, 0.0, depth));
	float shallowDamping = mix(0.2, 1.0, smoothstep(0.04, 0.5, depth));
	float detailScale = mix(1.0, 0.35 * shallowDamping, simWeight);
	vec2 slope = oceanSlope * detailScale + shoreSimSlope(uv) * simWeight;
	return normalize(vec3(-slope.x, 1.0, -slope.y));
}

// ---- Edge coverage ------------------------------------------------------------------------

// Coverage of the thin film over the bed; a little noise keeps the contact line organic.
float shoreFilmCoverage(float depth, vec2 xz) {
	float breakup = (waterFbm(xz * 9.0) - 0.5) * 0.004;
	return smoothstep(SHORE_FILM_START, SHORE_FILM_FULL, depth + breakup);
}

// ---- Foam ---------------------------------------------------------------------------------

// Noise sampled in a flow-aligned frame, scrolled by the velocity with two blended phases so
// the structures stream with the water instead of sliding.
float shoreFlowNoise(vec2 xz, vec2 velocity, float frequency, float stretch) {
	float speed = length(velocity);
	vec2 flowDir = speed > 0.02 ? velocity / speed : vec2(1.0, 0.0);
	vec2 side = vec2(-flowDir.y, flowDir.x);

	float time = G.camPos.w * 0.6;
	float phaseA = fract(time);
	float phaseB = fract(time + 0.5);
	float blend = abs(2.0 * phaseA - 1.0);
	float travel = min(speed, 2.5) * 0.9;

	vec2 pA = xz - velocity * 0.0 - flowDir * travel * phaseA;
	vec2 pB = xz - flowDir * travel * phaseB;
	vec2 qA = vec2(dot(pA, flowDir) / stretch, dot(pA, side)) * frequency;
	vec2 qB = vec2(dot(pB, flowDir) / stretch, dot(pB, side)) * frequency;

	return mix(waterFbm(qA + 3.7), waterFbm(qB + 11.3), blend);
}

// Foam coverage 0..1 built from the simulated foam amount shaped by streaks, clusters and bubbles.
float shoreFoamCoverage(vec2 xz, vec2 uv, float simWeight) {
	if (simWeight <= 0.0) {
		return waterFoamCoverage(xz, uv, 0.0);
	}

	float amount = textureLod(uFoam, uv, 0.0).r;
	vec2 velocity = textureLod(uW, uv, 0.0).gb;

	float streaks = shoreFlowNoise(xz, velocity, 2.6, 3.5);
	float clusters = shoreFlowNoise(xz + 40.0, velocity, 6.0, 1.6);
	float bubbles = waterValueNoise(xz * 38.0 + vec2(G.camPos.w * 0.02));

	float pattern = 0.55 * streaks + 0.45 * clusters;
	float threshold = 1.0 - amount * 1.05;
	float body = smoothstep(threshold, threshold + 0.22, pattern);
	float isolated = smoothstep(0.78, 0.9, bubbles) * smoothstep(0.05, 0.3, amount) * 0.7;
	float coverage = max(body * smoothstep(0.04, 0.25, amount), isolated);

	float oceanCoverage = waterFoamCoverage(xz, uv, 0.0);
	return clamp(mix(oceanCoverage, coverage, simWeight), 0.0, 1.0);
}

#endif
