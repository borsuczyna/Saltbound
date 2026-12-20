// Water surface attributes: open-ocean normal, FFT foam coverage and foam lighting.
// Include after water_common.glsl.
#ifndef WATER_SURFACE_GLSL
#define WATER_SURFACE_GLSL

#include "water_common.glsl"
#include "ocean_filter.glsl"

// Slope (dh/dx, dh/dz) of a normal.
vec2 waterSlopeFromNormal(vec3 normal) {
	return -normal.xz / max(normal.y, 1e-3);
}

// Filtered ocean surface of this fragment, computed once (derivatives need uniform control flow, so it is first
// evaluated by shoreSurfaceNormal and reused by the foam code).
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

// Open-ocean normal from a surface slope.
vec3 waterOpenOceanNormal(vec2 xz, vec2 slope) {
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
	float simFoamAmount = simWeight > 0.0 ? simFoam(uv).x : 0.0;
	float distanceToCamera = length(vec3(xz.x - G.camPos.x, G.camPos.y, xz.y - G.camPos.z));
	float oceanFoamAmount = waterOceanFiltered(xz, distanceToCamera).foam;

	float lace = waterFbm(xz * 1.7 + vec2(G.camPos.w * 0.05, 0.0));
	float streak = waterFbm(xz * vec2(0.35, 3.1) + 11.0);
	float breakup = lace * 0.65 + streak * 0.35;
	// The procedural breakup noise has metre-scale detail: fade it out before it aliases.
	breakup = mix(breakup, 0.5, smoothstep(30.0, 250.0, distanceToCamera));

	float simCoverage = smoothstep(0.18, 0.85, simFoamAmount + (breakup - 0.5) * 0.9) * smoothstep(0.02, 0.2, simFoamAmount);
	float oceanCoverage = smoothstep(0.35, 0.95, oceanFoamAmount + (breakup - 0.5) * 0.8);
	oceanCoverage *= smoothstep(0.05, 0.3, oceanFoamAmount) * 0.85;

	return clamp(mix(oceanCoverage, simCoverage, simWeight), 0.0, 1.0);
}

// Lit foam. Bubble foam is bright but not blown out: in the reference midday swash foam is only ~1.25x the
// dry sand next to it, so the albedo sits just above the sand's (~0.6).
const vec3 WATER_FOAM_ALBEDO = vec3(0.76, 0.77, 0.77);
// Foam is a thick multiple-scattering layer: sunlight diffuses round to faces turned away from the sun,
// so a backlit breaker face stays white instead of turning into a dark sky-lit band.
const float WATER_FOAM_DIFFUSE_SHARE = 0.4;

vec3 waterFoamColor(vec3 normal) {
	vec3 sunIlluminance = atmoSunIlluminanceAtGround(G.sunDir.y);
	float cosine = dot(normal, G.sunDir.xyz);
	float sunFacing = mix(max(cosine, 0.0), 0.5 + 0.5 * cosine, WATER_FOAM_DIFFUSE_SHARE);
	vec3 light = sunIlluminance * (sunFacing / WATER_PI) + atmoShIrradiance(normal);
	return WATER_FOAM_ALBEDO * light;
}

#endif
