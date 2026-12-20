// The floor of the palm grove, blended over the sand surface by the soil share of the sand simulation
// (field.soil, ground_soil.glsl) with a soft, blotchy edge where sand drifts over the soil and soil
// shows through the sand, and the litter the ground map lays on it.
//
// Two materials, mixed by the texture strength of the Ground panel: the photographed forest floor
// (shaders/terrain/floor: humus, sandy soil and leaf litter scans) and the procedural soil below,
// grey-brown packed earth with humus, crumbs and small clods, darker and muddy when wet.
//
// Included by sand_material.glsl after SandSurface; works on what buildSandSurface computed.
#ifndef SOIL_MATERIAL_GLSL
#define SOIL_MATERIAL_GLSL

#include "floor_material.glsl"

const vec3 SOIL_ALBEDO_DRY = vec3(0.25, 0.205, 0.16);
const vec3 SOIL_ALBEDO_HUMUS = vec3(0.15, 0.115, 0.085);
const vec3 SOIL_ALBEDO_SANDY = vec3(0.36, 0.30, 0.235);

const float SOIL_DRY_ROUGHNESS = 0.93;
const float SOIL_DAMP_ROUGHNESS = 0.75;
const float SOIL_MUD_ROUGHNESS = 0.38;

// Visible soil cover 0..1: the smooth share of the simulation broken into blotches at its edge. Pure
// sand and pure soil stay as they are.
float soilCover(float soil, vec2 p) {
	if (soil <= 0.002) {
		return 0.0;
	}
	float blotch = 0.55 * sandGradientNoise(p / 0.9 + 301.0) + 0.3 * sandGradientNoise(p / 0.24 + 17.0) + 0.15 * sandGradientNoise(p / 0.07 + 5.0);
	float edge = 2.0 * min(soil, 1.0 - soil);
	return smoothstep(0.3, 0.7, soil + 0.6 * blotch * edge);
}

// Humus gathers in patches, more where litter rots (the canopy of the ground map).
float soilHumusPatch(vec2 p, float canopy) {
	return smoothstep(-0.2, 0.6, 0.6 * sandGradientNoise(p / 1.7 + 77.0) + 0.4 * sandGradientNoise(p / 0.45 + 9.0) + 0.5 * canopy - 0.2);
}

// The procedural soil where `cover` says so. scan: albedo of the sand grain scan, which lends the
// soil its fine speckle at lower contrast.
void applyProceduralSoil(inout SandSurface surface, SandField field, vec2 p, float fine, float damp, float saturated, float film, vec3 scan, float cover, float humus) {
	vec3 dry = mix(SOIL_ALBEDO_DRY, SOIL_ALBEDO_HUMUS, humus);
	// Sand grains stay mixed into the soil near the beach.
	dry = mix(dry, SOIL_ALBEDO_SANDY, 0.5 * (1.0 - field.soil) * (1.0 - humus));
	dry *= mix(vec3(1.0), scan, 0.45);
	// Crumbs and small clods: a lumpy normal and their shadowed gaps.
	vec3 crumbs = sandNoiseDerivative(p / 0.035 + 13.0) * grainFootprintFade(0.035, fine);
	vec3 clods = sandNoiseDerivative(p / 0.11 + 71.0) * grainFootprintFade(0.11, fine);
	dry *= exp(0.18 * crumbs.x + 0.12 * clods.x);
	// Wet earth darkens far more than sand; soaked it turns to mud with a sheen.
	float mud = saturated * (1.0 - 0.5 * film);
	vec3 wet = dry * mix(1.0, 0.52, damp) * mix(1.0, 0.82, mud);
	float roughness = mix(mix(SOIL_DRY_ROUGHNESS, SOIL_DAMP_ROUGHNESS, damp), SOIL_MUD_ROUGHNESS, mud);
	vec2 lumps = (crumbs.yz * 0.10 + clods.yz * 0.16) * (1.0 - 0.7 * mud) * (1.0 - film);
	vec3 bumped = normalize(surface.normal + vec3(-lumps.x, 0.0, -lumps.y));

	surface.albedo = mix(surface.albedo, wet, cover);
	surface.normal = normalize(mix(surface.normal, bumped, cover));
	surface.roughness = mix(surface.roughness, mix(roughness, surface.roughness, film), cover);
	surface.occlusion *= mix(1.0, 0.9 + 0.1 * clamp(1.0 + crumbs.x, 0.0, 1.0), cover);
	surface.wetness = mix(surface.wetness, max(surface.wetness, 0.6 * damp), cover);
	// No quartz flakes in earth.
	surface.dryness *= 1.0 - cover;
	surface.glintMask *= 1.0 - cover;
}

SandSurface mixSandSurface(SandSurface a, SandSurface b, float w) {
	SandSurface s = b;
	s.normal = normalize(mix(a.normal, b.normal, w));
	s.specularNormal = normalize(mix(a.specularNormal, b.specularNormal, w));
	s.albedo = mix(a.albedo, b.albedo, w);
	s.roughness = mix(a.roughness, b.roughness, w);
	s.filmWeight = mix(a.filmWeight, b.filmWeight, w);
	s.wetness = mix(a.wetness, b.wetness, w);
	s.occlusion = mix(a.occlusion, b.occlusion, w);
	s.glintMask = mix(a.glintMask, b.glintMask, w);
	s.dryness = mix(a.dryness, b.dryness, w);
	return s;
}

// Replaces the sand by the floor of the grove. grad: d(xz)/d(screen); parallax on the terrain only.
void applySoil(inout SandSurface surface, SandField field, vec2 p, mat2 grad, float fine, float damp, float saturated, float film, vec3 scan, bool parallax) {
	float cover = soilCover(field.soil, p);
	float strength = groundFloorStrength();
	if (cover <= 0.0 && strength <= 0.0) {
		return;
	}
	float canopy = groundCoverAt(p).z;
	float litter = strength > 0.0 ? floorLitterAt(p, canopy) : 0.0;
	if (cover <= 0.0 && litter <= 0.01) {
		return;
	}
	// Dug out or buried, the litter is gone: a pit shows the sand (or soil) it was dug into.
	float surfaceHeight = floorSurfaceHeight(field, p, fine);
	litter *= floorLitterLeft(p, surfaceHeight);
	if (cover <= 0.0 && litter <= 0.01) {
		return;
	}
	float humus = soilHumusPatch(p, canopy);
	SandSurface procedural = surface;
	if (strength < 1.0 && cover > 0.0) {
		applyProceduralSoil(procedural, field, p, fine, damp, saturated, film, scan, cover, humus);
	}
	if (strength <= 0.0) {
		surface = procedural;
		return;
	}
	SandSurface scanned = surface;
	applyForestFloor(scanned, field, p, grad, fine, surfaceHeight, damp, saturated, film, floorShares(field, cover, humus, litter), parallax);
	surface = strength >= 1.0 ? scanned : mixSandSurface(procedural, scanned, strength);
}

#endif
