// Shoreline-specific water attributes: per-pixel surface height, one-sided shallow slopes, the combined
// sim / FFT / far-swell normal and the thin-film edge coverage.
// Include after water_surface.glsl (needs waterOceanFiltered, waterOpenOceanNormal, waterFbm).
#ifndef WATER_SHORE_GLSL
#define WATER_SHORE_GLSL

#include "water_surface.glsl"
#include "water_far_swell.glsl"
#include "water_film.glsl"

const float SHORE_FILM_START = 0.0012;     // depth (m) below which the water mesh is not drawn at all
const float SHORE_DEPTH_BIAS = 0.0025;     // lifts the film above the sand to avoid z-fighting

// ---- Per-pixel height ----------------------------------------------------------------------

// Surface elevation straight from the sim textures (bilinear, sub-cell accurate).
float shoreSurfaceHeight(vec2 uv) {
	return waterSimSurface(uv) + SHORE_DEPTH_BIAS;
}

// ---- View-ray refinement -------------------------------------------------------------------

const float SHORE_REFINE_TOLERANCE = 0.01;  // m: mesh height error below which the mesh hit is kept
const float SHORE_REFINE_REACH = 0.4;       // m: horizontal search radius around the mesh hit
const int SHORE_REFINE_STEPS = 6;

// Height of the view ray above the simulated surface at ray distance `rayDistance`.
float shoreRayClearance(vec3 rayDirection, float rayDistance) {
	vec3 point = G.camPos.xyz + rayDirection * rayDistance;
	return point.y - shoreSurfaceHeight(waterSimUV(point.xz));
}

// The polar water mesh is coarser than the sim (~0.13 x 0.15 m at 12 m against 0.10 m cells), so its
// triangles cut across a steep bore and shade as a saw-tooth ladder. Where the mesh visibly misses the
// sim surface, march the view ray across the neighbourhood and return its first crossing with the
// per-pixel surface. Seen from above only; the mesh hit is kept when no crossing is found.
vec3 shoreRefineSurfaceHit(vec3 meshPosition) {
	vec3 offset = meshPosition - G.camPos.xyz;
	float meshDistance = length(offset);
	vec3 rayDirection = offset / max(meshDistance, 1.0e-4);
	float mismatch = shoreRayClearance(rayDirection, meshDistance);
	if (abs(mismatch) < SHORE_REFINE_TOLERANCE) {
		return meshPosition;
	}

	float horizontalShare = max(length(rayDirection.xz), 0.1);
	float reach = min(SHORE_REFINE_REACH / horizontalShare, 0.5 * meshDistance);
	float previousDistance = meshDistance - reach;
	float previousClearance = shoreRayClearance(rayDirection, previousDistance);
	if (previousClearance <= 0.0) {
		return meshPosition;
	}

	for (int step = 1; step <= SHORE_REFINE_STEPS; ++step) {
		float rayDistance = meshDistance - reach + 2.0 * reach * float(step) / float(SHORE_REFINE_STEPS);
		float clearance = shoreRayClearance(rayDirection, rayDistance);
		if (clearance <= 0.0) {
			float crossing = previousClearance / max(previousClearance - clearance, 1.0e-6);
			float hitDistance = mix(previousDistance, rayDistance, crossing);
			return G.camPos.xyz + rayDirection * hitDistance;
		}
		previousDistance = rayDistance;
		previousClearance = clearance;
	}
	return meshPosition;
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
	vec2 pixelStepX = dFdx(xz);
	vec2 pixelStepY = dFdy(xz);
	float footprint = max(length(pixelStepX), length(pixelStepY));
	vec2 oceanSlope = waterOceanFiltered(xz, distanceToCamera).slope;
	if (simWeight <= 0.0) {
		vec2 openSwellSlope = farSwellSlope(xz, pixelStepX, pixelStepY, 1.0, gOceanSlopeVariance);
		return waterOpenOceanNormal(xz, oceanSlope + openSwellSlope);
	}

	// Retain wind ripples on the shelf, let the thinnest film settle.
	float shallowDamping = mix(0.08, 0.62, smoothstep(0.012, 0.42, depth));
	float detailScale = mix(1.0, shallowDamping, simWeight);
	gOceanSlopeVariance *= detailScale * detailScale;
	// The simulated surface carries the swell itself; the analytic trains only fill the blend band.
	vec2 swellSlope = farSwellSlope(xz, pixelStepX, pixelStepY, 1.0 - simWeight, gOceanSlopeVariance);
	vec2 flow = textureLod(uW, uv, 0.0).gb;
	float exposure = smoothstep(0.015, 0.23, depth) * simWeight;
	vec2 ripples = windRipple(xz, flow, footprint, G.camPos.w, exposure);
	vec2 slope = oceanSlope * detailScale + swellSlope + shoreSimSlope(uv) * simWeight + exposure * ripples;
	return normalize(vec3(-slope.x, 1.0, -slope.y));
}

// ---- Edge coverage ------------------------------------------------------------------------

// Coverage of the thin film over the bed. Thicker than a few millimetres the film is whole; a draining
// film breaks into sharp-edged mirror patches (water_film.glsl) with an organic contact line.
float shoreFilmCoverage(float depth, vec2 xz, float footprint) {
	float breakup = (waterFbm(xz * 9.0) - 0.5) * 0.0015;
	return filmDepthCoverage(depth + breakup, xz, footprint);
}

#endif
