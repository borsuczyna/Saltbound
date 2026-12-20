// Small noises of the plant materials: a hash, value noise (also wrapping round a trunk, so the
// bark has no seam) and a ridged variant whose thin valleys draw cracks and fibres.
#ifndef FLORA_NOISE_GLSL
#define FLORA_NOISE_GLSL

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

// Value noise that repeats every `period` cells along x (a whole number of cells round a trunk).
float floraWrappedNoise(vec2 p, float period) {
	vec2 cell = floor(p);
	vec2 blend = fract(p);
	blend = blend * blend * (3.0 - 2.0 * blend);
	float x0 = mod(cell.x, period);
	float x1 = mod(cell.x + 1.0, period);
	float a = floraHash(vec2(x0, cell.y));
	float b = floraHash(vec2(x1, cell.y));
	float c = floraHash(vec2(x0, cell.y + 1.0));
	float d = floraHash(vec2(x1, cell.y + 1.0));
	return mix(mix(a, b, blend.x), mix(c, d, blend.x), blend.y);
}

// 1 in the thin valleys where the noise crosses its middle, 0 elsewhere; `width` in noise units.
float floraRidge(float noise, float width) {
	return 1.0 - smoothstep(0.0, width, abs(noise - 0.5));
}

#endif
