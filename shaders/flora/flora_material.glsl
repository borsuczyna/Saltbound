// Surfaces of the generated plants: palm bark (flora_bark.glsl), the brown fibre of the leaf
// sheaths under the crown, roots, leaflets, rachis, dead fronds and shrub leaves
// (flora_leaf.glsl), coconuts, stems and the grass (whose colour the blade shader computes).
// Leaves carry a transmittance for the light that passes through the blade; bark and fibre bend
// the shading normal with their relief and darken its hollows.
#ifndef FLORA_MATERIAL_GLSL
#define FLORA_MATERIAL_GLSL

#include "flora_common.glsl"
#include "flora_bark.glsl"
#include "flora_leaf.glsl"

struct FloraSurface {
	vec3 albedo;
	vec3 transmit;
	vec3 normal;           // shading normal, facing the eye
	float roughness;
	float cavity;          // occlusion of the surface's own relief, 0..1
	bool leaf;
};

struct FloraMaterialInput {
	uint material;
	float param;           // along the part (rings of a trunk, share of a frond, a stem or a leaf)
	float across;          // round a trunk or stem, across a leaf
	float extra;           // height share of a trunk, share along a leaflet
	vec3 tint;
	float seed;
	bool underside;        // the back of a leaf faces the eye
	vec3 position;
	vec3 normal;           // facing the eye
	uint level;            // mesh level of detail
	float trunkLength;     // metres (palms)
};

FloraSurface floraFibre(FloraMaterialInput surfaceInput) {
	// Coarse woven fibres of the leaf sheaths: two crossing directions, ragged and hairy.
	float warp = floraValueNoise(vec2(surfaceInput.across * 70.0, surfaceInput.param * 3.0 + surfaceInput.seed * 13.0));
	float weft = floraValueNoise(vec2(surfaceInput.across * 9.0 + surfaceInput.param * 8.0, surfaceInput.param * 22.0));
	float strands = floraRidge(warp, 0.12) * 0.6 + floraRidge(weft, 0.1) * 0.4;
	FloraSurface surface;
	surface.albedo = mix(vec3(0.1, 0.067, 0.04), vec3(0.3, 0.21, 0.12), 0.35 * warp + 0.65 * strands);
	surface.transmit = vec3(0.0);
	surface.normal = surfaceInput.normal;
	surface.roughness = 0.95;
	surface.cavity = 0.7 + 0.3 * strands;
	surface.leaf = false;
	return surface;
}

FloraSurface floraTrunk(FloraMaterialInput surfaceInput) {
	FloraBarkInput bark;
	bark.around = surfaceInput.across;
	bark.ring = surfaceInput.param;
	bark.share = surfaceInput.extra;
	bark.along = surfaceInput.extra * max(surfaceInput.trunkLength, 0.5);
	bark.seed = fract(surfaceInput.seed * 3.17);
	// The nearest mesh models the lip near the foot; the shading adds the rest everywhere.
	bark.ringRelief = surfaceInput.level == 0u ? mix(0.35, 1.0, smoothstep(3.5, 6.0, bark.along)) : 1.0;
	float footprint = length(fwidth(surfaceInput.position));
	float ringFootprint = fwidth(bark.ring);
	bark.fade = vec3(1.0 - smoothstep(0.004, 0.012, footprint), 1.0 - smoothstep(0.0015, 0.005, footprint), 1.0 - smoothstep(0.05, 0.16, ringFootprint));

	FloraSurface surface;
	surface.normal = surfaceInput.normal;
	floraBark(bark, surfaceInput.position, surface.normal, surface.albedo, surface.roughness, surface.cavity);
	surface.transmit = vec3(0.0);
	surface.leaf = false;
	return surface;
}

FloraSurface floraLeafSurface(FloraLeafLook look, vec3 normal) {
	FloraSurface surface;
	surface.albedo = look.albedo;
	surface.transmit = look.transmit;
	surface.normal = normal;
	surface.roughness = look.roughness;
	surface.cavity = 1.0;
	surface.leaf = true;
	return surface;
}

FloraSurface floraMaterial(FloraMaterialInput surfaceInput) {
	uint material = surfaceInput.material;
	FloraSurface surface;
	surface.transmit = vec3(0.0);
	surface.normal = surfaceInput.normal;
	surface.roughness = 0.85;
	surface.cavity = 1.0;
	surface.leaf = false;

	if (material == FLORA_BARK) {
		surface = floraTrunk(surfaceInput);
	} else if (material == FLORA_FIBRE) {
		surface = floraFibre(surfaceInput);
	} else if (material == FLORA_LEAF) {
		FloraLeafLook look = floraLeaflet(surfaceInput.param, surfaceInput.across, surfaceInput.extra, surfaceInput.seed, surfaceInput.underside);
		surface = floraLeafSurface(look, surfaceInput.normal);
	} else if (material == FLORA_RACHIS) {
		FloraLeafLook look = floraRachis(surfaceInput.param, surfaceInput.extra, surfaceInput.across, surfaceInput.seed);
		surface = floraLeafSurface(look, surfaceInput.normal);
		surface.leaf = false;
	} else if (material == FLORA_DRY_LEAF) {
		FloraLeafLook look = floraDryLeaf(surfaceInput.param, surfaceInput.across, surfaceInput.extra, surfaceInput.seed);
		surface = floraLeafSurface(look, surfaceInput.normal);
	} else if (material == FLORA_SHRUB_LEAF) {
		FloraLeafLook look = floraShrubLeaf(surfaceInput.param, surfaceInput.across, surfaceInput.seed, surfaceInput.underside);
		surface = floraLeafSurface(look, surfaceInput.normal);
	} else if (material == FLORA_COCONUT) {
		float ripe = step(0.62, fract(surfaceInput.seed * 7.31 + surfaceInput.across * 0.01));
		surface.albedo = mix(vec3(0.24, 0.30, 0.07), vec3(0.34, 0.22, 0.10), ripe);
		surface.roughness = 0.5;
	} else if (material == FLORA_ROOT) {
		float streak = floraValueNoise(vec2(surfaceInput.across * 8.0, surfaceInput.param * 6.0 + surfaceInput.seed * 4.0));
		surface.albedo = mix(vec3(0.24, 0.18, 0.12), vec3(0.4, 0.33, 0.25), streak) * mix(1.0, 0.75, surfaceInput.param);
		surface.roughness = 0.9;
	} else if (material == FLORA_STEM) {
		surface.albedo = mix(vec3(0.24, 0.19, 0.13), vec3(0.30, 0.27, 0.16), surfaceInput.param);
	} else {
		// Grass: the blade shader passes the colour in the tint.
		surface.albedo = surfaceInput.tint;
		surface.transmit = surfaceInput.tint * vec3(0.42, 0.55, 0.32);
		surface.roughness = 0.5;
		surface.leaf = true;
		return surface;
	}

	surface.albedo *= surfaceInput.tint;
	surface.transmit *= surfaceInput.tint;
	return surface;
}

#endif
