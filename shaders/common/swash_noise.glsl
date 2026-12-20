// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/shaders/noise.wgsl
//
// Hashes and gradient noise shared by simulation and rendering (prefixed, so they do not clash
// with the terrain's own hashes).
#ifndef SWASH_NOISE_GLSL
#define SWASH_NOISE_GLSL

float swashHash21(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
	q += dot(q, q.yzx + 33.33);
	return fract((q.x + q.y) * q.z);
}

vec2 swashHash22(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
	q += dot(q, q.yzx + 33.33);
	return fract((q.xx + q.yz) * q.zy);
}

vec2 swashNoiseGrad(vec2 i) {
	float a = swashHash21(i) * 6.2831853;
	return vec2(cos(a), sin(a));
}

// Gradient noise, roughly -1..1.
float gnoise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = p - i;
	vec2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
	float a = dot(swashNoiseGrad(i), f);
	float b = dot(swashNoiseGrad(i + vec2(1.0, 0.0)), f - vec2(1.0, 0.0));
	float c = dot(swashNoiseGrad(i + vec2(0.0, 1.0)), f - vec2(0.0, 1.0));
	float d = dot(swashNoiseGrad(i + vec2(1.0, 1.0)), f - vec2(1.0, 1.0));
	return 1.5 * mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

#endif
