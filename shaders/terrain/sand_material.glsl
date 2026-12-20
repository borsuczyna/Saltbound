// Procedural sand detail: wind ripples, micro grain normals, mineral colour and
// sparkle. Every high-frequency term is faded by the pixel footprint (metres per
// pixel) so nothing shimmers at distance.
#ifndef SAND_MATERIAL_GLSL
#define SAND_MATERIAL_GLSL

#include "terrain_common.glsl"

const vec3 SAND_ALBEDO_PALE = vec3(0.64, 0.58, 0.47);
const vec3 SAND_ALBEDO_WARM = vec3(0.56, 0.47, 0.35);
const vec3 SAND_MINERAL_DARK = vec3(0.16, 0.13, 0.11);

const float RIPPLE_WAVELENGTH = 0.32;
const float RIPPLE_AMPLITUDE = 0.0022;
const float GRAIN_SCALE = 380.0;           // noise cells per metre
const float SPECK_CELL = 0.003;
const float SPARKLE_CELL = 0.004;
const float SPARKLE_MAX = 1.5;

// 1 when the feature is resolved by the pixel, 0 when it should be averaged out.
float footprintFade(float featureSize, float footprint) {
	return 1.0 - smoothstep(0.25 * featureSize, 0.8 * featureSize, footprint);
}

// How much wind ripples survive on this fragment.
float rippleStrength(float moisture, float disturbance, float film, float slope, float viewDistance) {
	float dryness = 1.0 - smoothstep(0.08, 0.55, moisture);
	float untouched = 1.0 - smoothstep(0.1, 0.7, disturbance);
	float levelGround = 1.0 - smoothstep(0.25, 0.65, slope);
	float nearField = 1.0 - smoothstep(60.0, 160.0, viewDistance);

	return dryness * untouched * levelGround * nearField * (1.0 - film);
}

// Slope (dh/dx, dh/dz) of two crossed ripple trains with warped phase.
vec2 rippleSlope(vec2 worldXZ, float footprint) {
	vec2 windDirection = normalize(vec2(0.82, 0.57));
	vec2 crossDirection = vec2(-windDirection.y, windDirection.x);
	float warp = valueNoise(worldXZ * 0.45) * 7.0 + valueNoise(worldXZ * 1.7) * 0.8;
	float patchiness = 0.45 + 0.55 * valueNoise(worldXZ * 0.12 + 17.0);

	float mainWaveNumber = 6.2831853 / RIPPLE_WAVELENGTH;
	float mainPhase = dot(worldXZ, windDirection) * mainWaveNumber + warp;
	vec2 mainSlope = windDirection * cos(mainPhase) * RIPPLE_AMPLITUDE * mainWaveNumber;

	float fineWaveNumber = mainWaveNumber * 2.3;
	float finePhase = dot(worldXZ, normalize(windDirection + 0.35 * crossDirection)) * fineWaveNumber + warp * 1.7;
	vec2 fineSlope = windDirection * cos(finePhase) * RIPPLE_AMPLITUDE * 0.18 * fineWaveNumber;

	float mainFade = footprintFade(RIPPLE_WAVELENGTH, footprint);
	float fineFade = footprintFade(RIPPLE_WAVELENGTH / 2.3, footprint);

	return patchiness * (mainSlope * mainFade + fineSlope * fineFade);
}

// Micro grain relief from the gradient of value noise.
vec2 grainSlope(vec2 worldXZ, float footprint) {
	float fade = footprintFade(1.0 / GRAIN_SCALE * 4.0, footprint);
	vec2 coordinate = worldXZ * GRAIN_SCALE;
	float epsilon = 0.5;
	float gradientX = valueNoise(coordinate + vec2(epsilon, 0.0)) - valueNoise(coordinate - vec2(epsilon, 0.0));
	float gradientZ = valueNoise(coordinate + vec2(0.0, epsilon)) - valueNoise(coordinate - vec2(0.0, epsilon));

	return vec2(gradientX, gradientZ) * 0.22 * fade;
}

// Dry sand colour: pale cream with large-scale warm patches and sparse dark minerals.
vec3 dryAlbedo(vec2 worldXZ, float footprint) {
	float patches = valueNoise(worldXZ * 0.35) * 0.6 + valueNoise(worldXZ * 2.3) * 0.4;
	vec3 base = mix(SAND_ALBEDO_PALE, SAND_ALBEDO_WARM, smoothstep(0.35, 0.75, patches) * 0.6);
	float grain = 0.88 + 0.24 * valueNoise(worldXZ * 140.0);
	grain = mix(1.0, grain, footprintFade(0.02, footprint));

	float speckHash = hash12(floor(worldXZ / SPECK_CELL));
	float speck = step(0.965, speckHash);
	float speckFade = footprintFade(SPECK_CELL, footprint);
	float speckAverage = 0.035 * 0.5;
	float speckAmount = mix(speckAverage, speck * 0.5, speckFade);

	return mix(base * grain, SAND_MINERAL_DARK, speckAmount);
}

// Sparse, stable glints from randomly oriented grains. Strictly clamped.
float sandSparkle(vec2 worldXZ, vec3 viewDir, vec3 sunDir, vec3 normal, float footprint) {
	vec2 cellId = floor(worldXZ / SPARKLE_CELL);
	float present = step(0.9985, hash12(cellId));
	vec2 tilt = (hash22(cellId + 11.0) - 0.5) * 1.2;
	vec3 grainNormal = normalize(normal + vec3(tilt.x, 0.0, tilt.y));
	float alignment = max(dot(grainNormal, normalize(viewDir + sunDir)), 0.0);
	float glint = pow(alignment, 600.0);

	return min(present * glint * 40.0, SPARKLE_MAX) * footprintFade(SPARKLE_CELL * 1.5, footprint);
}

#endif
