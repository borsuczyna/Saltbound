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
	float step = G.sim.z / G.sim.x;
	float centre = waterSimSurface(uv);
	float east = shoreNeighbourSurface(uv + vec2(step, 0.0), centre);
	float west = shoreNeighbourSurface(uv - vec2(step, 0.0), centre);
	float north = shoreNeighbourSurface(uv + vec2(0.0, step), centre);
	float south = shoreNeighbourSurface(uv - vec2(0.0, step), centre);
	return clamp(vec2(east - west, north - south) / (2.0 * G.sim.z), vec2(-1.0), vec2(1.0));
}

// Capillary-gravity ripples riding the local current. Use the same
// filtered cutoff for the displaced normal and its unresolved variance.
vec2 windRipple(vec2 p, vec2 flow, float footprint, float time, float exposure) {
	const vec3 k = vec3(34.0, 65.0, 112.0);
	vec3 phase = vec3(dot(p, vec2(0.80,-0.60)), dot(p, vec2(0.96,-0.28)),
			dot(p, vec2(0.28,-0.96)));
	vec3 doppler = vec3(dot(flow, vec2(0.80,-0.60)), dot(flow, vec2(0.96,-0.28)),
			dot(flow, vec2(0.28,-0.96)));
	vec3 omega = sqrt(9.81 * k + 0.000074 * k * k * k);
	// Bound flow distortion during reversals. The crest itself follows the solver.
	vec3 waves = cos(k * (phase - 0.035 * doppler) - omega * time + vec3(0.0,2.1,4.7));
	vec3 weight = 1.0 - smoothstep(vec3(0.65), vec3(2.6), footprint * k);
	vec3 amplitude = vec3(0.014, 0.010, 0.007);
	vec3 slope = waves * weight * amplitude;
	gOceanSlopeVariance += 0.5 * exposure * exposure * dot(amplitude * amplitude, vec3(1.0) - weight * weight);
	return vec2(0.8,-0.6) * slope.x + vec2(0.96,-0.28) * slope.y + vec2(0.28,-0.96) * slope.z;
}

vec3 shoreSurfaceNormal(vec2 xz, vec2 uv, float distanceToCamera, float simWeight, float depth) {
	float footprint = max(length(dFdx(xz)), length(dFdy(xz)));
	vec3 windNormal = waterSurfaceNormal(xz, uv, distanceToCamera, 0.0, depth);
	if (simWeight <= 0.0) return windNormal;
	vec2 oceanSlope = waterSlopeFromNormal(windNormal);
	// Retain wind ripples on the shelf, let the thinnest film settle.
	float shallowDamping = mix(0.08, 0.62, smoothstep(0.012, 0.42, depth));
	float detailScale = mix(1.0, shallowDamping, simWeight);
	gOceanSlopeVariance *= detailScale * detailScale;
	vec2 flow = textureLod(uW, uv, 0.0).gb;
	float exposure = smoothstep(0.015, 0.23, depth) * simWeight;
	vec2 ripples = windRipple(xz, flow, footprint, G.camPos.w, exposure);
	vec2 slope = oceanSlope * detailScale + shoreSimSlope(uv) * simWeight + exposure * ripples;
	return normalize(vec3(-slope.x, 1.0, -slope.y));
}

// ---- Edge coverage ------------------------------------------------------------------------

// Coverage of the thin film over the bed; a little noise keeps the contact line organic.
float shoreFilmCoverage(float depth, vec2 xz) {
	float breakup = (waterFbm(xz * 9.0) - 0.5) * 0.004;
	return smoothstep(SHORE_FILM_START, SHORE_FILM_FULL, depth + breakup);
}

// ---- Foam ---------------------------------------------------------------------------------

// Two overlapping short backtraces in world space. Rotating world coordinates
// by the local flow angle stretches the pattern without bound far from (0,0).
// Only the bounded offsets depend on velocity. The returning phase has zero weight.
// Broken rings on the millimetre/centimetre scale. These modulate the
// transported surface population only. No bubbles can appear from noise.
float bubbleRim(vec2 p, float footprint) {
	vec2 grid = p * 62.0;
	vec2 id = floor(grid);
	vec2 jitter = vec2(waterHash(id), waterHash(id + 7.3)) - 0.5;
	float radius = 0.09 + 0.20 * waterHash(id - 9.2);
	float d = abs(length(fract(grid) - 0.5 - jitter * 0.31) - radius);
	float aa = clamp(footprint * 31.0, 0.01, 0.22);
	float rim = 1.0 - smoothstep(0.015, 0.055 + aa, d);
	return rim * (0.055 / (0.055 + aa)) * (1.0 - smoothstep(0.004, 0.013, footprint));
}

float shoreLace(vec2 p, float footprint) {
	float patches = waterValueNoise(p * 3.2);
	float cells = waterValueNoise(p * 10.0 + patches * 1.7);
	float pores = waterValueNoise(p * 31.0 + cells * 1.3);
	float grain = waterValueNoise(p * 85.0);
	float threads = 1.0 - smoothstep(0.01, 0.13, abs(pores - 0.5));
	float resolved = 1.0 - smoothstep(0.006, 0.032, footprint);
	float detail = (grain - 0.5) * (1.0 - smoothstep(0.003, 0.012, footprint));
	float lace = 0.52 * patches + 0.34 * cells + 0.14 * mix(0.5, threads, resolved);
	return lace + 0.21 * detail + 0.55 * bubbleRim(p, footprint);
}

float shoreFoamCoverage(vec2 xz, vec2 uv, float simWeight) {
	float footprint = max(length(dFdx(xz)), length(dFdy(xz)));
	float ocean = waterFoamCoverage(xz, uv, 0.0);
	if (simWeight <= 0.0) return ocean;

	float amount = textureLod(uFoam, uv, 0.0).r;
	if (amount < 0.01) return ocean * (1.0 - simWeight);
	vec2 velocity = textureLod(uW, uv, 0.0).gb;
	velocity *= min(1.0, 1.8 / max(length(velocity), 0.001));
	const float cycle = 0.48;
	vec2 phases = fract(G.camPos.w / cycle + vec2(0.0, 0.5));
	vec2 travel = velocity * cycle;
	float a = shoreLace(xz - travel * (phases.x - 0.5), footprint);
	float b = shoreLace(xz - travel * (phases.y - 0.5) + vec2(12.7, 5.2), footprint);
	float pattern = mix(a, b, abs(2.0 * phases.x - 1.0));

	// Sparse patches in the wake, perforated whitewater at the crest.
	float threshold = mix(0.75, 0.31, sqrt(amount));
	float coverage = smoothstep(threshold - 0.09, threshold + 0.09, pattern);
	coverage *= smoothstep(0.01, 0.15, amount) * (0.42 + 0.47 * amount);
	float distant = 0.75 * amount;
	coverage = mix(coverage, distant, smoothstep(0.04, 0.22, footprint));
	return mix(ocean, coverage, simWeight);
}

#endif
