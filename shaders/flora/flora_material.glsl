// Surfaces of the generated plants: ringed grey palm bark, the brown fibre of the crown collar,
// glossy yellow-green palm leaflets, dead brown fronds, coconuts, waxy shrub leaves, stems and the
// grass (whose colour the blade shader computes). Leaves carry a transmittance for the light that
// passes through the blade.
#ifndef FLORA_MATERIAL_GLSL
#define FLORA_MATERIAL_GLSL

#include "flora_common.glsl"

struct FloraSurface {
	vec3 albedo;
	vec3 transmit;
	float roughness;
	bool leaf;
};

float floraHash(vec2 p) {
	vec3 p3 = fract(vec3(p.xyx) * 0.1031);
	p3 += dot(p3, p3.yzx + 33.33);
	return fract((p3.x + p3.y) * p3.z);
}

float floraValueNoise(vec2 p) {
	vec2 cell = floor(p);
	vec2 blend = fract(p);
	blend = blend * blend * (3.0 - 2.0 * blend);
	float a = floraHash(cell);
	float b = floraHash(cell + vec2(1.0, 0.0));
	float c = floraHash(cell + vec2(0.0, 1.0));
	float d = floraHash(cell + vec2(1.0, 1.0));
	return mix(mix(a, b, blend.x), mix(c, d, blend.x), blend.y);
}

// `param`: along the part, `across`: round a trunk or across a leaf, `underside`: the back of a leaf.
FloraSurface floraMaterial(uint material, float param, float across, vec3 tint, float seed, bool underside) {
	FloraSurface surface;
	surface.transmit = vec3(0.0);
	surface.leaf = false;
	surface.roughness = 0.85;

	if (material == FLORA_BARK) {
		// Leaf scars ring the trunk; fibres run along it.
		float ring = fract(param);
		float scar = smoothstep(0.0, 0.1, ring) * (1.0 - smoothstep(0.82, 1.0, ring));
		float fibres = floraValueNoise(vec2(across * 46.0, param * 1.5 + seed * 17.0));
		float patches = floraValueNoise(vec2(across * 5.0, param * 0.21 + seed * 7.0));
		vec3 grey = mix(vec3(0.30, 0.27, 0.23), vec3(0.42, 0.39, 0.34), patches);
		surface.albedo = grey * mix(0.58, 1.0, scar) * (0.86 + 0.24 * fibres);
		surface.roughness = 0.9;
	} else if (material == FLORA_FIBRE) {
		float fibres = floraValueNoise(vec2(across * 60.0, param * 9.0 + seed * 13.0));
		surface.albedo = mix(vec3(0.20, 0.13, 0.07), vec3(0.34, 0.24, 0.13), fibres);
		surface.roughness = 0.95;
	} else if (material == FLORA_LEAF) {
		// Yellow-green and glossy above, paler below; tips and old leaflets yellower.
		float tip = smoothstep(0.72, 1.0, param) * 0.45;
		vec3 green = mix(vec3(0.15, 0.25, 0.05), vec3(0.30, 0.32, 0.08), tip);
		float midrib = 1.0 - smoothstep(0.0, 0.12, abs(across - 0.5));
		green = mix(green, vec3(0.36, 0.36, 0.14), 0.35 * midrib);
		surface.albedo = underside ? green * 1.18 + vec3(0.025, 0.025, 0.01) : green;
		surface.transmit = surface.albedo * vec3(0.9, 1.0, 0.55) * 0.85;
		surface.roughness = underside ? 0.65 : 0.42;
		surface.leaf = true;
	} else if (material == FLORA_DRY_LEAF) {
		float streak = floraValueNoise(vec2(across * 9.0, param * 23.0 + seed * 5.0));
		surface.albedo = mix(vec3(0.27, 0.18, 0.09), vec3(0.45, 0.34, 0.19), streak);
		surface.transmit = surface.albedo * vec3(0.8, 0.6, 0.35) * 0.45;
		surface.roughness = 0.8;
		surface.leaf = true;
	} else if (material == FLORA_COCONUT) {
		float ripe = step(0.62, fract(seed * 7.31 + across * 0.01));
		surface.albedo = mix(vec3(0.24, 0.30, 0.07), vec3(0.34, 0.22, 0.10), ripe);
		surface.roughness = 0.5;
	} else if (material == FLORA_SHRUB_LEAF) {
		float vein = 1.0 - smoothstep(0.0, 0.08, abs(across - 0.5));
		vec3 green = mix(vec3(0.10, 0.22, 0.06), vec3(0.20, 0.30, 0.10), 0.4 * vein + 0.25 * param);
		surface.albedo = underside ? green * 1.25 + vec3(0.03, 0.035, 0.015) : green;
		surface.transmit = surface.albedo * vec3(0.85, 1.0, 0.5) * 0.7;
		surface.roughness = underside ? 0.7 : 0.32;
		surface.leaf = true;
	} else if (material == FLORA_STEM) {
		surface.albedo = mix(vec3(0.24, 0.19, 0.13), vec3(0.30, 0.27, 0.16), param);
	} else {
		// Grass: the blade shader passes the colour in the tint.
		surface.albedo = tint;
		surface.transmit = tint * vec3(0.42, 0.55, 0.32);
		surface.roughness = 0.5;
		surface.leaf = true;
		return surface;
	}

	surface.albedo *= tint;
	surface.transmit *= tint;
	return surface;
}

#endif
