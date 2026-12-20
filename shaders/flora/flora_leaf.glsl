// Leaves of the generated plants, procedural: coconut leaflets (deep, saturated green and glossy
// above, paler and matte below, a pale midrib, fine parallel veins, some tips dried brown), the
// golden petiole and green rachis, dead straw-coloured fronds, the waxy leaves of the shrubs with
// their pinnate veins. Every leaf passes light on through the blade: thin edges more than the
// midrib, the veins darker against the light. Fine patterns fade with the pixel footprint.
#ifndef FLORA_LEAF_GLSL
#define FLORA_LEAF_GLSL

#include "flora_noise.glsl"

struct FloraLeafLook {
	vec3 albedo;
	vec3 transmit;
	float roughness;
};

// Parallel veins across a blade, `d` 0 at the midrib .. 1 at the edge; fades when sub-pixel.
float floraVeins(float d, float count) {
	float coordinate = d * count;
	float visible = 1.0 - smoothstep(0.25, 0.6, fwidth(coordinate));
	return pow(abs(sin(coordinate * 3.14159265)), 10.0) * visible;
}

// A coconut leaflet: `frondShare` along the frond (constant on a leaflet), `across` 0..1 over
// the blade, `along` 0 at the rachis .. 1 at the tip.
FloraLeafLook floraLeaflet(float frondShare, float across, float along, float seed, bool underside) {
	float d = clamp(abs(across - 0.5) * 2.0, 0.0, 1.0);
	float id = floraHash(vec2(frondShare * 1931.0, seed * 97.0));
	float bright = 0.88 + 0.24 * id;
	vec3 top = vec3(0.048, 0.122, 0.02) * bright;
	vec3 below = vec3(0.098, 0.158, 0.056) * bright;
	vec3 green = underside ? below : top;
	// Younger, sunnier tips a touch yellower; a few leaflets dried brown at the tip.
	green = mix(green, green * vec3(1.35, 1.12, 0.7), smoothstep(0.55, 1.0, along) * 0.5);
	float dries = step(0.62, floraHash(vec2(id * 31.0, seed)));
	float dryTip = smoothstep(0.86 + 0.1 * id, 0.98, along) * dries;
	float midrib = 1.0 - smoothstep(0.0, 0.08, d);
	float veins = floraVeins(d, 6.0);
	float edge = smoothstep(0.86, 1.0, d);

	FloraLeafLook look;
	look.albedo = mix(green, vec3(0.2, 0.21, 0.06), 0.6 * midrib);
	look.albedo *= 1.0 - 0.08 * veins - 0.12 * edge;
	look.albedo = mix(look.albedo, vec3(0.3, 0.22, 0.11), dryTip);
	// Light through the blade: yellow-green, the thin edges brightest, midrib and veins dark.
	float thin = mix(0.55, 1.0, d) * (1.0 - 0.45 * veins) * (1.0 - 0.6 * midrib);
	look.transmit = vec3(0.2, 0.32, 0.035) * thin * bright;
	look.transmit = mix(look.transmit, vec3(0.22, 0.13, 0.04), dryTip);
	look.roughness = underside ? 0.6 : mix(0.3, 0.42, edge);
	return look;
}

// Petiole and rachis of a green frond: golden at the clasping base, green further out.
FloraLeafLook floraRachis(float frondShare, float petioleShare, float across, float seed) {
	float streak = floraValueNoise(vec2(across * 6.0, frondShare * 40.0 + seed * 9.0));
	vec3 golden = vec3(0.36, 0.25, 0.08);
	vec3 green = vec3(0.13, 0.17, 0.05);
	FloraLeafLook look;
	look.albedo = mix(golden, green, smoothstep(0.3, 1.0, petioleShare)) * (0.9 + 0.2 * streak);
	look.transmit = vec3(0.0);
	look.roughness = 0.45;
	return look;
}

// A dead frond: straw to grey-brown, streaked, some leaflets darker and weathered.
FloraLeafLook floraDryLeaf(float param, float across, float along, float seed) {
	float streak = floraValueNoise(vec2(across * 9.0, param * 23.0 + seed * 5.0));
	float weathered = floraHash(vec2(param * 977.0, seed * 13.0));
	FloraLeafLook look;
	look.albedo = mix(vec3(0.34, 0.25, 0.14), vec3(0.54, 0.43, 0.27), streak) * mix(0.72, 1.05, weathered);
	look.albedo *= 1.0 - 0.2 * smoothstep(0.8, 1.0, along);
	look.transmit = look.albedo * vec3(0.75, 0.55, 0.3) * 0.5;
	look.roughness = 0.78;
	return look;
}

// A shrub leaf (naupaka, sea hibiscus): rich, waxy green, the midrib and pinnate veins paler.
FloraLeafLook floraShrubLeaf(float along, float across, float seed, bool underside) {
	float d = clamp(abs(across - 0.5) * 2.0, 0.0, 1.0);
	float midrib = 1.0 - smoothstep(0.0, 0.07, d);
	float sideVein = (1.0 - smoothstep(0.0, 0.25, fwidth(along * 9.0 - d * 3.0)))
		* pow(abs(sin((along * 9.0 - d * 3.0) * 3.14159265)), 14.0) * (1.0 - d);
	float id = floraHash(vec2(seed * 71.0, 3.1));
	vec3 top = mix(vec3(0.055, 0.15, 0.026), vec3(0.09, 0.19, 0.035), 0.4 * along + 0.3 * id);
	vec3 below = vec3(0.13, 0.21, 0.075);
	FloraLeafLook look;
	look.albedo = mix(underside ? below : top, vec3(0.2, 0.26, 0.09), 0.5 * midrib + 0.25 * sideVein);
	look.transmit = vec3(0.17, 0.29, 0.04) * (1.0 - 0.5 * midrib - 0.3 * sideVein);
	look.roughness = underside ? 0.62 : 0.28;
	return look;
}

#endif
