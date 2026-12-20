#ifndef CACHE_LOOKUP_GLSL
#define CACHE_LOOKUP_GLSL
#include "bindings.glsl"
// Clamp inside each 256² page so filtering cannot mix atlas quadrants.
vec4 lightPage(vec2 uv, float page) {
	vec2 safeUV = clamp(uv, vec2(0.5/256.0), vec2(1.0-0.5/256.0));
	return textureLod(uLightCache, (safeUV + vec2(page,0.0))*0.5, 0.0);
}

// RGB is incoming diffuse bounce divided by pi, A is visible cosine weight.
// For raised receivers the lower hemisphere sees the ground below.
vec3 cachedAmbient(vec3 p, vec3 n) {
	vec2 uv = p.xz/G.sim.x + 0.5;
	vec4 gi = lightPage(uv,1.0);
	float down = clamp(0.5 - 0.5*n.y,0.0,1.0);
	return atmoShIrradiance(n)*gi.a + gi.rgb*(1.0-down) + lightPage(uv,0.0).rgb*down;
}
#endif
