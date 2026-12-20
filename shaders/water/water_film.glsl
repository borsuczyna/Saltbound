// Thin-film mirror and dewetting, shared by the water surface (a draining swash film) and the sand
// material (the gloss a drained film leaves on the bed, foam.b). A film thinner than a few millimetres does
// not drain evenly: it breaks into sharp-edged mirror patches 0.3 - 1 m across, separated by matte wet
// sand, and the patches shrink as the film thins or the gloss fades.
// Self-contained (only needs bindings.glsl), so the terrain shaders can include it.
#ifndef WATER_FILM_GLSL
#define WATER_FILM_GLSL

const float FILM_DEWETTING_DEPTH = 0.004;      // m: films thinner than this break into patches
const float FILM_FIRST_GAP = 0.15;             // blotch level where the first gaps open
const float FILM_LAST_PATCH = 0.85;            // blotch level of the last surviving patches

float filmHash(vec2 p) {
	vec3 p3 = fract(vec3(p.xyx) * 0.1031);
	p3 += dot(p3, p3.yzx + 33.33);
	return fract((p3.x + p3.y) * p3.z);
}

float filmValueNoise(vec2 p) {
	vec2 cell = floor(p);
	vec2 fraction = fract(p);
	fraction = fraction * fraction * (3.0 - 2.0 * fraction);
	float a = filmHash(cell);
	float b = filmHash(cell + vec2(1.0, 0.0));
	float c = filmHash(cell + vec2(0.0, 1.0));
	float d = filmHash(cell + vec2(1.0, 1.0));
	return mix(mix(a, b, fraction.x), mix(c, d, fraction.x), fraction.y);
}

// Blotch field 0..1 with patches ~0.3 - 1 m across and lobed edges.
float filmBlotches(vec2 xz) {
	float coarse = filmValueNoise(xz * 1.3 + vec2(3.1, 7.7));
	float medium = filmValueNoise(xz * 3.1 + vec2(11.3, 2.9));
	float lobes = filmValueNoise(xz * 8.0 + vec2(5.2, 13.4));
	return coarse * 0.6 + medium * 0.3 + lobes * 0.1;
}

// Fraction of the bed covered by mirror film for a film level (1 = intact, 0 = gone). Patches disappear
// where the blotch field is lowest first; the edge is one or two pixels wide at any distance.
float filmMirrorCoverage(float level, vec2 xz, float footprint) {
	if (level >= 1.0) {
		return 1.0;
	}
	if (level <= 0.0) {
		return 0.0;
	}

	float threshold = mix(FILM_FIRST_GAP, FILM_LAST_PATCH, 1.0 - max(level, 0.0));
	float edge = clamp(2.5 * footprint, 0.006, 0.25);
	// The last patches shrink away as the level reaches zero, so dry sand never carries a mirror.
	float lastPatches = smoothstep(0.0, 0.12, level);
	return smoothstep(threshold - edge, threshold + edge, filmBlotches(xz)) * lastPatches;
}

// Coverage of a water film of the given depth (m) over the bed.
float filmDepthCoverage(float depth, vec2 xz, float footprint) {
	return filmMirrorCoverage(depth / FILM_DEWETTING_DEPTH, xz, footprint);
}

#endif
