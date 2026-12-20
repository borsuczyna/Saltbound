// Ocean debug views, selected by G.misc.x (CLI: --debug N). Values 0..5 are used by other systems.
//   10 = filtered FFT normal only          (normal * 0.5 + 0.5)
//   11 = slope variance (roughness widening) heat map: black -> red -> yellow
//   12 = foam coverage only
//   13 = sun glitter only
//   14 = reflected sky only (no SSR, no glitter)
//   15 = screen-space reflection only (rgb * confidence)
// Included at the end of water_reflection.glsl; needs water_common.glsl, atmosphere.glsl and ocean_filter.glsl.
#ifndef OCEAN_DEBUG_GLSL
#define OCEAN_DEBUG_GLSL

bool waterDebugActive() {
	return G.misc.x > 9.5 && G.misc.x < 15.5;
}

// Returns the colour to write for the active debug view. Call only when waterDebugActive().
vec3 waterDebugView(vec3 normal, vec3 viewDir, vec3 position, float foam, float alpha) {
	int mode = int(G.misc.x + 0.5);
	vec3 reflected = normalize(vec3(reflect(-viewDir, normal).x, max(reflect(-viewDir, normal).y, 0.02), reflect(-viewDir, normal).z));

	if (mode == 10) return normal * 0.5 + 0.5;
	if (mode == 11) {
		float heat = clamp(gOceanSlopeVariance * 20.0, 0.0, 1.0);
		return vec3(heat * 2.0, heat * heat * 2.0 - 0.6, 0.0) * 0.5;
	}
	if (mode == 12) return vec3(foam);
	if (mode == 13) return waterSunGlitter(normal, viewDir, alpha) * 0.02;
	if (mode == 14) return atmoSkyRadiance(reflected) * waterFresnel(max(dot(normal, viewDir), 1e-3));
	vec4 traced = waterScreenSpaceReflection(position, reflected, 0.0);
	return traced.rgb * traced.a;
}

#endif
