// Granite surface of the reference film's boulders (B:\Saltbound_work\film\rocks\REPORT.md):
// pale warm-grey base, irregular dark lichen / mafic blotches, pale feldspar patches, sub-centimetre
// grain speckle, a light dusting of sand at the foot, green algae where permanently submerged and
// a water film that darkens and glosses the surface below the recent water line.
//
// All patterns are evaluated in rock-local metres, so they stick to the rock, and every octave
// finer than the pixel footprint fades to its mean, which keeps the result stable under TAA.
#ifndef ROCK_MATERIAL_GLSL
#define ROCK_MATERIAL_GLSL

#include "rock_noise.glsl"

// Linear albedos measured against the film's sand under the same light (REPORT.md, section 3).
const vec3 ROCK_BASE_WARM = vec3(0.275, 0.232, 0.185);
const vec3 ROCK_BASE_COOL = vec3(0.235, 0.222, 0.205);
const vec3 ROCK_LICHEN = vec3(0.075, 0.066, 0.058);
const vec3 ROCK_FELDSPAR = vec3(0.52, 0.49, 0.45);
const vec3 ROCK_SAND_DUST = vec3(0.58, 0.47, 0.37);
const vec3 ROCK_ALGAE_DARK = vec3(0.035, 0.060, 0.022);
const vec3 ROCK_ALGAE_LIGHT = vec3(0.090, 0.150, 0.040);
// Mean albedo of the dry surface, for the heightfield GI and secondary paths.
const vec3 ROCK_MEAN_ALBEDO = vec3(0.225, 0.198, 0.165);

const float ROCK_DRY_ROUGHNESS = 0.72;
const float ROCK_WET_ROUGHNESS = 0.10;
const float ROCK_WET_DARKENING = 0.45;

struct RockMaterialInput {
	vec3 localMetres;       // rock-local position in metres
	vec3 worldPos;
	vec3 worldNormal;       // smooth normal of the distance field
	mat3 localToWorld;      // rotation of the instance
	float footprint;        // pixel footprint in metres
	float seed;             // per-instance colour seed
	float tint;             // -1 cool grey .. 1 warm
	float lichen;           // lichen cover multiplier
	float wetness;          // [0, 1]
	float sandHeight;       // sand surface below the point
};

struct RockMaterial {
	vec3 albedo;
	float roughness;
	vec3 normal;
	float wetness;
};

// Band-limited step: edges widen to the pixel footprint instead of aliasing.
float rockPatternStep(float threshold, float value, float sharpness, float footprintBlur) {
	float width = sharpness + footprintBlur;
	return smoothstep(threshold - width, threshold + width, value);
}

// Height of the micro relief (metres) used for bump mapping: grain clusters and fine pitting.
float rockMicroRelief(vec3 point, float footprint) {
	float clusters = rockFbm(point, 0.030, 2, footprint);
	float grains = rockGradientNoise(point / 0.0045) * rockFootprintFade(0.0045, footprint);
	return 0.0016 * clusters + 0.00045 * grains;
}

vec3 rockBumpedNormal(vec3 point, vec3 normalLocal, float footprint, float strength) {
	const float offset = 0.0012;
	float centre = rockMicroRelief(point, footprint);
	vec3 gradient = vec3(
		rockMicroRelief(point + vec3(offset, 0.0, 0.0), footprint) - centre,
		rockMicroRelief(point + vec3(0.0, offset, 0.0), footprint) - centre,
		rockMicroRelief(point + vec3(0.0, 0.0, offset), footprint) - centre) / offset;
	vec3 tangential = gradient - normalLocal * dot(gradient, normalLocal);

	return normalize(normalLocal - strength * tangential);
}

RockMaterial evaluateRockMaterial(RockMaterialInput surfaceInput) {
	vec3 point = surfaceInput.localMetres + surfaceInput.seed * vec3(37.1, 11.3, 23.7);
	float footprint = surfaceInput.footprint;
	float blur = footprint * 6.0;

	// Base: warm or cool granite with broad weathering variation.
	vec3 base = mix(ROCK_BASE_COOL, ROCK_BASE_WARM, 0.5 + 0.5 * surfaceInput.tint);
	base *= 1.0 + 0.16 * rockFbm(point, 0.35, 2, footprint);

	// Dark lichen / mafic blotches: irregular, sharp-edged, clustered patches of 1-10 cm.
	float blotchField = rockFbm(point + 5.0, 0.16, 3, footprint) + 0.45 * rockFbm(point + 9.0, 0.035, 2, footprint);
	float blotchThreshold = mix(0.30, -0.02, clamp(surfaceInput.lichen, 0.0, 1.0));
	blotchField += 0.12 * rockFbm(point + 71.0, 0.009, 2, footprint);
	float blotches = rockPatternStep(blotchThreshold, blotchField, 0.03, blur);

	// Pale feldspar patches: the "camouflage" pattern of light flecks between the blotches.
	float feldsparField = rockFbm(point + 17.0, 0.040, 2, footprint) + 0.5 * rockFbm(point + 3.0, 0.011, 1, footprint);
	float feldspar = rockPatternStep(0.30, feldsparField, 0.04, blur) * (1.0 - blotches);

	vec3 albedo = mix(base, ROCK_FELDSPAR, 0.5 * feldspar);
	albedo = mix(albedo, ROCK_LICHEN, 0.8 * blotches);

	// Mottling: dark mica / hornblende specks of a few millimetres to 2 cm, the film's
	// salt-and-pepper texture between the blotches.
	float speckField = rockFbm(point + 61.0, 0.014, 2, footprint);
	float specks = rockPatternStep(0.20, speckField, 0.05, blur) * rockFootprintFade(0.014, footprint);
	albedo = mix(albedo, ROCK_LICHEN * 1.3, 0.55 * specks * (1.0 - blotches));

	// Grain speckle: individual crystals, averaged away when smaller than a pixel.
	float grain = rockGradientNoise(point / 0.0035) * rockFootprintFade(0.0035, footprint)
			+ 0.8 * rockGradientNoise(point / 0.007 + 13.0) * rockFootprintFade(0.007, footprint);
	albedo *= 1.0 + 0.2 * grain;

	// Sand dusting at the foot of the rock, thickest just above the sand surface.
	float heightAboveSand = surfaceInput.worldPos.y - surfaceInput.sandHeight;
	float dust = 0.0;
	if (heightAboveSand < 0.07) {
		float dustNoise = rockFbm(point + 23.0, 0.05, 2, footprint);
		dust = (1.0 - smoothstep(0.0, 0.035 + 0.03 * dustNoise, heightAboveSand)) * smoothstep(-0.25, 0.6, surfaceInput.worldNormal.y + 0.5);
		dust = clamp(dust, 0.0, 1.0);
		dust *= 1.0 - 0.6 * clamp(surfaceInput.wetness, 0.0, 1.0);
		albedo = mix(albedo, ROCK_SAND_DUST, 0.6 * dust);
	}

	// Algae on permanently submerged rock.
	float submergedDepth = -surfaceInput.worldPos.y;
	float algaeCover = 0.0;
	if (submergedDepth > 0.08) {
		algaeCover = smoothstep(0.08, 0.55, submergedDepth) * smoothstep(-0.2, 0.5, rockFbm(point + 31.0, 0.12, 3, footprint) + 0.3);
		vec3 algae = mix(ROCK_ALGAE_DARK, ROCK_ALGAE_LIGHT, 0.5 + 0.5 * rockFbm(point + 47.0, 0.05, 2, footprint));
		albedo = mix(albedo, algae, 0.85 * algaeCover);
	}

	// Water film: darker, more saturated, glossy; it also fills the micro relief.
	float wetness = clamp(max(surfaceInput.wetness, algaeCover), 0.0, 1.0);
	float luminance = dot(albedo, vec3(0.2126, 0.7152, 0.0722));
	vec3 saturated = max(mix(vec3(luminance), albedo, 1.25), vec3(0.0));
	albedo = mix(albedo, saturated * ROCK_WET_DARKENING, wetness);

	float roughness = mix(ROCK_DRY_ROUGHNESS + 0.08 * blotches - 0.06 * feldspar, ROCK_WET_ROUGHNESS, wetness);

	vec3 normalLocal = transpose(surfaceInput.localToWorld) * surfaceInput.worldNormal;
	float bumpStrength = mix(1.0, 0.45, wetness) * (1.0 - 0.6 * dust);
	vec3 bumped = rockBumpedNormal(point, normalLocal, footprint, bumpStrength);

	RockMaterial material;
	material.albedo = albedo;
	material.roughness = roughness;
	material.normal = normalize(surfaceInput.localToWorld * bumped);
	material.wetness = wetness;
	return material;
}

#endif
