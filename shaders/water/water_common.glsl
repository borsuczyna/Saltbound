// Water surface shared helpers: constants, sim-domain lookups, noise, absorption coefficients.
// Include AFTER nothing: this file pulls in bindings, atmosphere and ocean itself.
#ifndef WATER_COMMON_GLSL
#define WATER_COMMON_GLSL

#include "bindings.glsl"
#include "atmosphere.glsl"
#include "ocean.glsl"
#include "sim_state.glsl"

const float WATER_PI = 3.14159265;
const float WATER_IOR = 1.333;
const float WATER_F0 = 0.02;
const float WATER_MIN_DEPTH = 0.004;
const float WATER_FULL_DEPTH = 0.06;
const float WATER_DOMAIN_BLEND = 0.1;              // fraction of the domain size used as FFT blend band

// Absorption per meter (red dies first): 0.3 m of water is nearly colourless over sand.
const vec3 WATER_ABSORPTION = vec3(0.45, 0.07, 0.04);
// In-scatter albedo: 2 - 4 m of clear water reads saturated turquoise (reference linear ~(0.15, 0.3, 0.33)).
const vec3 WATER_SCATTER_ALBEDO = vec3(0.04, 0.20, 0.20);
// Suspended sand scatters tan-orange light; only visible at high concentration (bores, impacts).
const vec3 WATER_SEDIMENT_SCATTER = vec3(0.35, 0.22, 0.12);

// ---- Sim domain ----------------------------------------------------------------------------

vec2 waterSimUV(vec2 xz) {
	return xz / G.sim.x + 0.5;
}

// Distance in meters from xz to the domain border (positive inside).
float waterDomainEdgeDistance(vec2 xz) {
	vec2 q = abs(xz);
	return 0.5 * G.sim.x - max(q.x, q.y);
}

bool waterInsideDomain(vec2 xz) {
	return waterDomainEdgeDistance(xz) > 0.0;
}

// 1 deep inside the sim domain, 0 at its border and outside (smooth over the outer band).
float waterSimWeight(vec2 xz) {
	// Debug view 5: ignore the simulated surface and draw the pure FFT ocean (A/B test).
	if (int(G.misc.x + 0.5) == 5) {
		return 0.0;
	}

	float band = WATER_DOMAIN_BLEND * G.sim.x;
	return smoothstep(0.0, band, waterDomainEdgeDistance(xz));
}

// Depth of the drawn surface (surf_faces.comp): the solver's water with the faces of the fronts.
float waterSimDepth(vec2 uv) {
	return simWaterDepth(uv);
}

float waterBedHeight(vec2 uv) {
	return simSandHeight(uv);
}

// Simulated water surface elevation: the level of the drawn surface.
float waterSimSurface(vec2 uv) {
	return simWaterLevel(uv);
}

// ---- Camera / depth reconstruction -----------------------------------------------------------

vec3 waterWorldFromDepth(vec2 screenUV, float deviceDepth) {
	vec4 clip = vec4(screenUV * 2.0 - 1.0, deviceDepth, 1.0);
	vec4 world = G.invViewProj * clip;
	return world.xyz / world.w;
}

vec2 waterProjectToScreen(vec3 worldPos, out float deviceDepth) {
	vec4 clip = G.viewProj * vec4(worldPos, 1.0);
	vec3 ndc = clip.xyz / max(clip.w, 1e-5);
	deviceDepth = ndc.z;
	return ndc.xy * 0.5 + 0.5;
}

// ---- Noise ---------------------------------------------------------------------------------

float waterHash(vec2 p) {
	vec3 p3 = fract(vec3(p.xyx) * 0.1031);
	p3 += dot(p3, p3.yzx + 33.33);
	return fract((p3.x + p3.y) * p3.z);
}

float waterValueNoise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	float a = waterHash(i);
	float b = waterHash(i + vec2(1.0, 0.0));
	float c = waterHash(i + vec2(0.0, 1.0));
	float d = waterHash(i + vec2(1.0, 1.0));
	return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float waterFbm(vec2 p) {
	float sum = 0.0;
	float amplitude = 0.5;
	for (int octave = 0; octave < 4; ++octave) {
		sum += amplitude * waterValueNoise(p);
		p = p * 2.03 + vec2(17.1, 9.2);
		amplitude *= 0.5;
	}
	return sum;
}

#endif
