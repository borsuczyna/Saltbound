// Sub-pixel jitter of the temporal anti-aliasing (src/renderer/taa.rs): every frame the whole
// raster image is shifted by G.misc.yz (NDC units, zero with TAA off) so the resolve
// (shaders/taa/taa_resolve.comp) can gather many sample positions per pixel. Everything drawn into
// the colour and depth targets must take the same shift, and everything that turns a texel of
// those targets back into a ray or a world position must take it out again:
//   - raster passes add it to their clip position (taaJitterClip);
//   - shaders that trace their own surface (rocks, scatter) follow the interpolated position of a
//     jittered proxy, or unjitter their screen ray (taaUnjitteredNdc);
//   - screen-space passes reading the depth target (ambient occlusion, water refraction and
//     reflection, the underwater grade) reconstruct with taaWorldFromDepth and project back with
//     taaJitteredScreenUv.
// The sky is drawn without jitter: it has no edges of its own and stays exact (the resolve keeps
// pure sky pixels as they are).
#ifndef SCREEN_JITTER_GLSL
#define SCREEN_JITTER_GLSL

#include "bindings.glsl"

vec2 taaJitterNdc() {
	return G.misc.yz;
}

// Clip position of a vertex in the jittered image.
vec4 taaJitterClip(vec4 clip) {
	clip.xy += taaJitterNdc() * clip.w;
	return clip;
}

// NDC (unjittered camera) of the point a texel of the jittered targets at screen uv sampled.
vec2 taaUnjitteredNdc(vec2 screenUv) {
	return screenUv * 2.0 - 1.0 - taaJitterNdc();
}

// World position of the depth sample at screen uv of the jittered depth target.
vec3 taaWorldFromDepth(vec2 screenUv, float deviceDepth) {
	vec4 world = G.invViewProj * vec4(taaUnjitteredNdc(screenUv), deviceDepth, 1.0);
	return world.xyz / world.w;
}

// Screen uv where a world point lands in the jittered targets; `deviceDepth` its depth there.
vec2 taaJitteredScreenUv(vec3 worldPos, out float deviceDepth) {
	vec4 clip = G.viewProj * vec4(worldPos, 1.0);
	vec3 ndc = clip.xyz / max(clip.w, 1e-5);
	deviceDepth = ndc.z;
	return (ndc.xy + taaJitterNdc()) * 0.5 + 0.5;
}

#endif
