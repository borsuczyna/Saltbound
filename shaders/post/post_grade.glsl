// Image-space grading helpers used by post_composite.comp: vignette, underwater grade
// and triangular dithering.

#ifndef POST_GRADE_GLSL
#define POST_GRADE_GLSL

#include "bindings.glsl"

// Aspect-corrected radial darkening, strength 0 = off. Operates on linear colour.
vec3 applyVignette(vec3 color, vec2 uv, float strength)
{
	vec2 centered = (uv - 0.5) * vec2(G.screen.x / G.screen.y, 1.0);
	float falloff = smoothstep(0.35, 1.1, length(centered));

	return color * (1.0 - strength * falloff);
}

// World-space distance from the camera to the opaque surface at uv (sky gets a large value).
float sceneDistance(vec2 uv)
{
	float depth = textureLod(uSceneDepth, uv, 0.0).r;
	vec4 world = G.invViewProj * vec4(uv * 2.0 - 1.0, depth, 1.0);

	return length(world.xyz / world.w - G.camPos.xyz);
}

// Mild cool-green grade plus slight distance-dependent chromatic absorption.
// Only active when the camera is underwater (G.sea.y > 0.5).
vec3 applyUnderwaterGrade(vec3 color, vec2 uv)
{
	if (G.sea.y <= 0.5)
	{
		return color;
	}

	const vec3 TINT = vec3(0.70, 0.92, 0.88);
	const vec3 ABSORPTION_PER_METER = vec3(0.012, 0.003, 0.004);
	const float MAX_DISTANCE = 80.0;

	float distanceToSurface = min(sceneDistance(uv), MAX_DISTANCE);
	vec3 absorption = exp(-ABSORPTION_PER_METER * distanceToSurface);

	return color * TINT * absorption;
}

// Interleaved gradient noise in [0,1).
float interleavedGradientNoise(vec2 pixel)
{
	return fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));
}

// Triangular-PDF noise in [-1,1], scaled to one 8-bit step, animated per frame.
vec3 triangularDither(vec2 pixel)
{
	vec2 frameShift = vec2(5.588238) * mod(G.sea.w, 64.0);
	vec2 shifted = pixel + frameShift;

	vec3 noiseA = vec3(
		interleavedGradientNoise(shifted),
		interleavedGradientNoise(shifted + vec2(17.0, 31.0)),
		interleavedGradientNoise(shifted + vec2(43.0, 7.0)));
	vec3 noiseB = vec3(
		interleavedGradientNoise(shifted.yx + vec2(11.0, 3.0)),
		interleavedGradientNoise(shifted.yx + vec2(29.0, 53.0)),
		interleavedGradientNoise(shifted.yx + vec2(61.0, 19.0)));

	return (noiseA + noiseB - 1.0) * (1.0 / 255.0);
}

#endif
