// The photographed forest floor over the sand: humus and sandy soil where the soil tracer of the sand
// simulation lies (sandy near the beach and between the humus patches), the leaf litter scan wherever
// the ground map lays litter, on the soil and spilled over the sand. Layers cover each other by
// height: a thin soil cover shows only its clods with sand in the hollows, a little litter only the
// highest leaves. Wet soil darkens, soaked it turns to mud and water stands in its hollows.
//
// Included by soil_material.glsl (after SandSurface and SandField).
#ifndef FLOOR_MATERIAL_GLSL
#define FLOOR_MATERIAL_GLSL

#include "floor_parallax.glsl"
#include "litter_common.glsl"

// Strength of the normals of the scans on the ground.
const float FLOOR_BUMP = 1.0;

// What the ground map and the sand simulation say about a point of the floor.
struct FloorShares {
	float soil;      // visible soil cover over the sand (soilCover)
	float humus;     // humus patches, 0..1
	float sandy;     // share of the sandy soil scan in the soil
	float litter;    // amount of leaf litter (floorLitterAmount)
};

// Amount of leaf litter at p as the terrain shows it, washing included.
float floorLitterAt(vec2 p, float canopy) {
	if (groundLitterDensity() <= 0.0) {
		return 0.0;
	}
	vec2 wash = textureLod(uLitterWash, groundUv(p), 0.0).xy;
	return floorLitterAmount(groundLitterAt(p), canopy, wash);
}

// Height of the visible ground at p: the main grid and the fine relief, as the terrain is drawn.
float floorSurfaceHeight(SandField field, vec2 p, float fine) {
	return field.baseHeight + sandRelief(p, fine).x;
}

// Share of the litter of the ground map that still lies on the surface at p: the litter lay on the
// undisturbed ground (uRestHeight), so where sand was dug out from under it, it went with the sand,
// and where sand was heaped over it, it is buried (as the litter pieces, litter_place.glsl).
const float FLOOR_LITTER_DUG_START = 0.02;
const float FLOOR_LITTER_DUG_END = 0.05;
const float FLOOR_LITTER_BURIED_START = 0.008;
const float FLOOR_LITTER_BURIED_END = 0.03;

float floorLitterLeft(vec2 p, float surfaceHeight) {
	float change = surfaceHeight - textureLod(uRestHeight, groundUv(p), 0.0).r;
	return (1.0 - smoothstep(FLOOR_LITTER_DUG_START, FLOOR_LITTER_DUG_END, -change))
		* (1.0 - smoothstep(FLOOR_LITTER_BURIED_START, FLOOR_LITTER_BURIED_END, change));
}

FloorShares floorShares(SandField field, float soilCover, float humusPatch, float litter) {
	FloorShares shares;
	shares.soil = soilCover;
	shares.humus = humusPatch;
	shares.sandy = floorSandyShare(field.soil, humusPatch);
	shares.litter = litter;
	return shares;
}

// The soil scans at a place: humus, sandy soil, or both joined by height.
FloorTexel floorSoil(FloorPlace place, float sandy) {
	if (sandy <= 0.001) {
		return floorSample(FLOOR_HUMUS, place);
	}
	if (sandy >= 0.999) {
		return floorSample(FLOOR_SANDY, place);
	}
	FloorTexel humus = floorSample(FLOOR_HUMUS, place);
	FloorTexel sand = floorSample(FLOOR_SANDY, place);
	return floorMix(humus, sand, floorHeightShare(humus.height, sand.height, sandy, 0.2));
}

vec3 floorNormal(vec2 groundSlope, vec2 detail) {
	vec2 slope = groundSlope + FLOOR_BUMP * detail;
	return normalize(vec3(-slope.x, 1.0, -slope.y));
}

// Lays the floor over the sand surface. grad: d(xz)/d(screen), fine: metres per pixel; parallax only
// where the screen gradients are those of the terrain. surfaceHeight: floorSurfaceHeight.
void applyForestFloor(inout SandSurface surface, SandField field, vec2 p, mat2 grad, float fine, float surfaceHeight, float damp, float saturated, float film, FloorShares shares, bool parallax) {
	if (shares.soil <= 0.0 && shares.litter <= 0.01) {
		return;
	}
	vec3 toEye = G.camPos.xyz - vec3(p.x, field.baseHeight, p.y);
	float distanceToEye = length(toEye);
	vec3 view = toEye / max(distanceToEye, 1e-4);
	FloorPlace place;
	place.p = p;
	place.grad = grad;
	place.slope = field.baseSlope;
	place.height = surfaceHeight;
	place.far = smoothstep(FLOOR_FAR_START, FLOOR_FAR_END, distanceToEye);
	place.footprint = fine;

	bool litterOn = shares.litter > 0.01;
	if (parallax && place.far <= 0.0) {
		int top = litterOn && shares.litter > 0.45 ? FLOOR_LITTER : (shares.sandy > 0.5 ? FLOOR_SANDY : FLOOR_HUMUS);
		place = floorParallax(place, top, view, distanceToEye, top == FLOOR_LITTER ? shares.litter : shares.soil);
	}

	vec3 albedo = surface.albedo;
	vec3 normal = surface.normal;
	float roughness = surface.roughness;
	float occlusion = 1.0;
	float puddle = 0.0;
	float cover = 0.0;
	vec3 level = floorNormal(field.baseSlope, vec2(0.0));

	// The litter first: where it covers everything, the soil below is not fetched.
	FloorTexel leaves;
	float leafOpacity = 0.0;
	if (litterOn) {
		leaves = floorSample(FLOOR_LITTER, place);
		leafOpacity = floorHeightOpacity(leaves.height, shares.litter, floorSoftness(fine, floorTile(FLOOR_LITTER)));
	}

	if (shares.soil > 0.0 && leafOpacity < 0.995) {
		FloorTexel soil = floorSoil(place, shares.sandy);
		float opacity = floorHeightOpacity(soil.height, shares.soil, floorSoftness(fine, floorTile(FLOOR_HUMUS)));
		// Soaked soil turns to mud; water stands in its hollows.
		float mud = saturated * (1.0 - 0.5 * film);
		puddle = mud * (1.0 - smoothstep(0.25, 0.6, soil.height));
		vec3 wet = soil.albedo * mix(1.0, 0.52, damp) * mix(1.0, 0.8, mud) * mix(1.0, 0.85, puddle);
		float soilRoughness = mix(mix(soil.roughness, 0.74, damp), 0.38, mud);
		soilRoughness = mix(mix(soilRoughness, 0.1, puddle), surface.roughness, film);
		vec3 soilNormal = floorNormal(field.baseSlope, soil.slope * (1.0 - 0.8 * puddle) * (1.0 - film));
		albedo = mix(albedo, wet, opacity);
		normal = normalize(mix(normal, soilNormal, opacity));
		roughness = mix(roughness, soilRoughness, opacity);
		occlusion = mix(1.0, mix(1.0, soil.occlusion, 0.7), opacity);
		puddle *= opacity;
		cover = opacity;
	}

	if (leafOpacity > 0.0) {
		float opacity = leafOpacity;
		vec3 wet = leaves.albedo * mix(1.0, 0.58, damp);
		float leafRoughness = mix(mix(leaves.roughness, 0.55, damp), surface.roughness, film);
		albedo = mix(albedo, wet, opacity);
		normal = normalize(mix(normal, floorNormal(field.baseSlope, leaves.slope), opacity));
		roughness = mix(roughness, leafRoughness, opacity);
		occlusion = mix(occlusion, mix(1.0, leaves.occlusion, 0.8), opacity);
		puddle *= 1.0 - opacity;
		cover = max(cover, opacity);
	}

	surface.albedo = albedo;
	surface.normal = normal;
	surface.roughness = roughness;
	surface.occlusion *= occlusion;
	surface.wetness = mix(surface.wetness, max(surface.wetness, max(0.6 * damp, puddle)), cover);
	// Standing water in the mud is a flat mirror like the film on the sand.
	surface.filmWeight = max(surface.filmWeight, puddle);
	surface.specularNormal = normalize(mix(surface.specularNormal, level, puddle));
	// No quartz flakes in earth or on leaves.
	surface.dryness *= 1.0 - cover;
	surface.glintMask *= 1.0 - cover;
}

#endif
