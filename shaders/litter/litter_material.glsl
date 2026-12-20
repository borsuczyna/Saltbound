// Colours and roughness of the litter: dry palm leaflets and fronds bleached to straw and grey, dead
// broad leaves, weathered wood and bark, coconut husk fibre and the nut, and the green pieces of
// shrubs and grass tussocks that fell apart. Wet litter is darker and
// glossier. Procedural from the mesh uv (u along the piece, v across or around it); the leaves take
// their colour and mottling from the leaf litter scan of the forest floor (floor_textures.glsl), so the
// pieces lying on the ground match the litter photographed into it. Fragment stage only.
#ifndef LITTER_MATERIAL_GLSL
#define LITTER_MATERIAL_GLSL

#include "litter_kinds.glsl"
#include "sand_noise.glsl"
#include "floor_textures.glsl"

// Colour of a leaf from the litter scan: a spot of the scan picked by the seed of the piece (a few
// centimetres of it, the colour of one leaf there), mottled by the scan at full resolution laid along
// the piece. size: metres the piece spans along u and v.
vec3 litterScanColor(float seed, vec2 uv, vec2 size) {
	vec2 spot = vec2(fract(seed * 13.71 + 0.17), fract(seed * 7.33 + 0.61));
	float tile = groundFloorMeanSurface(FLOOR_LITTER).z * groundFloorTiling();
	vec3 coarse = textureLod(uFloorAlbedo, vec3(spot, FLOOR_LITTER), 6.0).rgb;
	vec3 fine = texture(uFloorAlbedo, vec3(spot + uv * size / tile, FLOOR_LITTER)).rgb;
	float mottle = clamp(sqrt(floorLuma(fine) / max(floorLuma(coarse), 1e-3)), 0.7, 1.35);
	return floorGrade(FLOOR_LITTER, coarse) * mottle;
}

struct LitterMaterial {
	vec3 albedo;
	float roughness;
	float translucency; // thin leaves let some light through
};

LitterMaterial litterMaterial(uint kind, vec2 uv, vec3 world, float wet, float seed) {
	LitterMaterial m;
	float n = sandGradientNoise(world.xz * 23.0 + seed * 17.0);
	float fine = sandGradientNoise(vec2(uv.x * 60.0, uv.y * 6.0) + seed * 31.0);
	m.translucency = 0.0;
	if (kind == LITTER_LEAFLET || kind == LITTER_FROND) {
		// Bleached straw to grey-brown, veins along the leaflet, dark rot spots.
		vec3 straw = mix(vec3(0.50, 0.40, 0.25), vec3(0.36, 0.31, 0.25), seed);
		float veins = 0.5 + 0.5 * cos(uv.y * 40.0 + fine);
		m.albedo = straw * (0.88 + 0.12 * veins) * exp(0.15 * n);
		float rot = smoothstep(0.55, 0.8, sandGradientNoise(world.xz * 9.0 + seed * 5.0));
		m.albedo = mix(m.albedo, vec3(0.16, 0.12, 0.08), 0.6 * rot);
		m.albedo = mix(m.albedo, litterScanColor(seed, uv, vec2(0.3, 0.02)), 0.45 * groundFloorStrength());
		m.roughness = 0.75;
		m.translucency = 0.25;
	} else if (kind == LITTER_LEAF) {
		vec3 brown = mix(vec3(0.38, 0.24, 0.12), vec3(0.27, 0.17, 0.09), seed);
		m.albedo = brown * exp(0.2 * n + 0.08 * fine);
		m.albedo = mix(m.albedo, litterScanColor(seed, uv, vec2(0.07, 0.05)), 0.65 * groundFloorStrength());
		m.roughness = 0.7;
		m.translucency = 0.3;
	} else if (kind == LITTER_HUSK) {
		// Coir fibre: stringy, warm brown, lighter inside.
		float fibre = 0.5 + 0.5 * sin(uv.x * 140.0 + 4.0 * fine);
		m.albedo = mix(vec3(0.33, 0.21, 0.11), vec3(0.47, 0.34, 0.20), 0.5 * fibre) * exp(0.12 * n);
		m.roughness = 0.9;
	} else if (kind == LITTER_SPRIG) {
		// A green stem of a shrub that fell apart, with its waxy leaves (as flora_leaf.glsl draws
		// them on the living shrub): v beyond 2 is across a leaf, below it round the stem.
		if (uv.y > 1.5) {
			float d = clamp(abs(uv.y - 2.5) * 2.0, 0.0, 1.0);
			float midrib = 1.0 - smoothstep(0.0, 0.07, d);
			vec3 top = mix(vec3(0.055, 0.15, 0.026), vec3(0.09, 0.19, 0.035), 0.4 * uv.x + 0.3 * seed);
			m.albedo = mix(top, vec3(0.2, 0.26, 0.09), 0.5 * midrib) * exp(0.08 * n);
			m.roughness = 0.35;
			m.translucency = 0.35;
		} else {
			m.albedo = mix(vec3(0.24, 0.19, 0.13), vec3(0.30, 0.27, 0.16), uv.x) * exp(0.1 * n);
			m.roughness = 0.75;
		}
	} else if (kind == LITTER_TUFT) {
		// Marram blades of a tussock that fell apart: green with straw tips, dead ones straw
		// throughout, sandy at the foot (flora_grass_blade.glsl). v is the seed of the blade.
		vec3 green = mix(vec3(0.075, 0.15, 0.035), vec3(0.13, 0.2, 0.05), fract(uv.y * 7.31));
		vec3 straw = mix(vec3(0.36, 0.31, 0.19), vec3(0.45, 0.39, 0.25), fract(uv.y * 3.17));
		float dryTip = smoothstep(0.7, 1.0, uv.x) * (0.25 + 0.6 * fract(uv.y * 5.71));
		m.albedo = mix(green, straw, uv.y < 0.2 ? 1.0 : dryTip);
		m.albedo = mix(m.albedo, vec3(0.38, 0.32, 0.22), 1.0 - smoothstep(0.0, 0.12, uv.x));
		m.roughness = 0.5;
		m.translucency = 0.3;
	} else if (kind == LITTER_COCONUT) {
		// Dry nut in its husk: brown with grey weathered patches and fibre streaks.
		float streak = 0.5 + 0.5 * sin(uv.y * 90.0 + 3.0 * fine);
		vec3 shell = mix(vec3(0.30, 0.20, 0.11), vec3(0.37, 0.33, 0.28), smoothstep(0.2, 0.7, n));
		m.albedo = shell * (0.9 + 0.1 * streak);
		m.roughness = 0.65;
	} else {
		// Weathered wood: grey bark, lighter where it broke, chips pale.
		float grain = 0.5 + 0.5 * sin(uv.y * 25.0 + uv.x * 3.0 + 6.0 * fine);
		vec3 bark = mix(vec3(0.27, 0.22, 0.17), vec3(0.38, 0.34, 0.29), seed);
		if (kind == LITTER_CHIP) {
			bark = mix(vec3(0.52, 0.42, 0.30), vec3(0.40, 0.33, 0.25), seed);
		}
		float broken = smoothstep(0.96, 0.995, abs(2.0 * uv.x - 1.0));
		m.albedo = mix(bark * (0.85 + 0.15 * grain), vec3(0.58, 0.48, 0.35), broken) * exp(0.15 * n);
		m.roughness = 0.85;
	}
	m.albedo *= mix(1.0, 0.55, wet);
	m.roughness = mix(m.roughness, 0.4, 0.7 * wet);
	return m;
}

#endif
