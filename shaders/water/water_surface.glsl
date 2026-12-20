// Water surface attributes: blended sim/FFT normal and foam coverage + foam shading.
// Include after water_common.glsl.
#ifndef WATER_SURFACE_GLSL
#define WATER_SURFACE_GLSL

#include "water_common.glsl"
#include "ocean_filter.glsl"

// Slope (dh/dx, dh/dz) of a normal.
vec2 waterSlopeFromNormal(vec3 normal) {
	return -normal.xz / max(normal.y, 1e-3);
}

// Central-difference slope of the simulated surface, spacing = cell size.
vec2 waterSimSlope(vec2 uv) {
	float cell = G.sim.z;
	float uvStep = cell / G.sim.x;
	float dx = waterSimSurface(uv + vec2(uvStep, 0.0)) - waterSimSurface(uv - vec2(uvStep, 0.0));
	float dz = waterSimSurface(uv + vec2(0.0, uvStep)) - waterSimSurface(uv - vec2(0.0, uvStep));
	return clamp(vec2(dx, dz) / (2.0 * cell), vec2(-1.5), vec2(1.5));
}

// Filtered ocean surface of this fragment, computed once (derivatives need uniform control flow, so it is first
// evaluated by waterSurfaceNormal and reused by the foam code).
OceanFiltered gWaterOcean;
bool gWaterOceanReady = false;

OceanFiltered waterOceanFiltered(vec2 xz, float distanceToCamera) {
	if (!gWaterOceanReady) {
		gWaterOcean = oceanFilteredSurface(xz, distanceToCamera);
		gOceanSlopeVariance = gWaterOcean.variance;
		gWaterOceanReady = true;
	}
	return gWaterOcean;
}

// Final surface normal: sim gradient + ocean detail inside the domain, pure ocean outside.
vec3 waterSurfaceNormal(vec2 xz, vec2 uv, float distanceToCamera, float simWeight, float depth) {
	vec2 oceanSlope = waterOceanFiltered(xz, distanceToCamera).slope;
	float shallowDamping = mix(0.25, 1.0, smoothstep(0.05, 0.6, depth));
	float detailScale = mix(1.0, 0.3 * shallowDamping, simWeight);
	vec2 slope = oceanSlope * detailScale;

	if (simWeight > 0.0) slope += waterSimSlope(uv) * simWeight;
	vec3 normal = normalize(vec3(-slope.x, 1.0, -slope.y));

	// At grazing angles waves would tilt the normal away from the viewer, which shows as dark dashes along the
	// horizon. Bend such normals back so the surface never faces away (cheap stand-in for wave self-shadowing).
	vec3 toCamera = normalize(vec3(G.camPos.x - xz.x, max(G.camPos.y, 0.05), G.camPos.z - xz.y));
	float facing = dot(normal, toCamera);
	const float minimumFacing = 0.08;
	if (facing < minimumFacing) normal = normalize(normal + toCamera * (minimumFacing - facing));
	return normal;
}

// Foam coverage 0..1: swash foam from the sim, procedural lacy foam from the FFT ocean.
float waterFoamCoverage(vec2 xz, vec2 uv, float simWeight) {
	float simFoam = simWeight > 0.0 ? textureLod(uFoam, uv, 0.0).r : 0.0;
	float distanceToCamera = length(vec3(xz.x - G.camPos.x, G.camPos.y, xz.y - G.camPos.z));
	float oceanFoamAmount = waterOceanFiltered(xz, distanceToCamera).foam;

	float lace = waterFbm(xz * 1.7 + vec2(G.camPos.w * 0.05, 0.0));
	float streak = waterFbm(xz * vec2(0.35, 3.1) + 11.0);
	float breakup = lace * 0.65 + streak * 0.35;
	// The procedural breakup noise has metre-scale detail: fade it out before it aliases.
	breakup = mix(breakup, 0.5, smoothstep(30.0, 250.0, distanceToCamera));

	float simCoverage = smoothstep(0.18, 0.85, simFoam + (breakup - 0.5) * 0.9) * smoothstep(0.02, 0.2, simFoam);
	float oceanCoverage = smoothstep(0.35, 0.95, oceanFoamAmount + (breakup - 0.5) * 0.8);
	oceanCoverage *= smoothstep(0.05, 0.3, oceanFoamAmount) * 0.85;

	return clamp(mix(oceanCoverage, simCoverage, simWeight), 0.0, 1.0);
}

vec3 waterFoamColor(vec3 normal) {
	vec3 sunIlluminance = atmoSunIlluminanceAtGround(G.sunDir.y);
	float sunFacing = max(dot(normal, G.sunDir.xyz), 0.0);
	vec3 light = sunIlluminance * (sunFacing / WATER_PI) + atmoShIrradiance(normal);
	return vec3(0.88, 0.9, 0.9) * light;
}

#endif
