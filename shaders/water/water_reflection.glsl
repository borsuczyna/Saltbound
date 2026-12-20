// Water reflection helpers: Fresnel, GGX sun glitter and a short screen-space reflection trace.
// Include after water_common.glsl.
#ifndef WATER_REFLECTION_GLSL
#define WATER_REFLECTION_GLSL

#include "water_common.glsl"
#include "ocean_filter.glsl"

const int SSR_LINEAR_STEPS = 24;
const int SSR_BINARY_STEPS = 5;

float waterFresnel(float cosTheta) {
	float fresnel = pow(1.0 - clamp(cosTheta, 0.0, 1.0), 5.0);
	return WATER_F0 + (1.0 - WATER_F0) * fresnel;
}

// Roughness (GGX alpha) = analytic floor + the unresolved slope variance read from the mip chain
// (gOceanSlopeVariance, written by waterOceanFiltered; GGX alpha^2 ~ slope variance).
float waterGlitterRoughness(float distanceToCamera, float depth) {
	float distanceTerm = 0.03 + distanceToCamera * 0.00002;
	// Unresolved ripples roughen shallow water, but a film of a few millimetres is a near-perfect mirror.
	float shallowTerm = 0.03 * smoothstep(0.006, 0.03, depth) * (1.0 - smoothstep(0.05, 0.4, depth));
	float baseAlpha = distanceTerm + shallowTerm;
	float alphaSquared = baseAlpha * baseAlpha + gOceanSlopeVariance;
	return clamp(sqrt(alphaSquared), 0.025, 0.45);
}

// Specular anti-aliasing: widen the lobe by the screen-space variation of the shading normal.
float waterFilterRoughness(float alpha, vec3 normal) {
	vec2 slope = -normal.xz / max(normal.y, 1e-3);
	vec2 slopeDx = dFdx(slope);
	vec2 slopeDy = dFdy(slope);
	float filterVariance = min(0.25 * (dot(slopeDx, slopeDx) + dot(slopeDy, slopeDy)), 0.18);
	return sqrt(alpha * alpha + filterVariance);
}

float waterGgxDistribution(float normalDotHalf, float alpha) {
	float alphaSquared = alpha * alpha;
	float denominator = normalDotHalf * normalDotHalf * (alphaSquared - 1.0) + 1.0;
	return alphaSquared / (WATER_PI * denominator * denominator);
}

// Height-correlated Smith visibility term V = G / (4 NoL NoV).
float waterSmithVisibility(float normalDotLight, float normalDotView, float alpha) {
	float alphaSquared = alpha * alpha;
	float lambdaView = normalDotLight * sqrt(normalDotView * normalDotView * (1.0 - alphaSquared) + alphaSquared);
	float lambdaLight = normalDotView * sqrt(normalDotLight * normalDotLight * (1.0 - alphaSquared) + alphaSquared);
	return 0.5 / max(lambdaView + lambdaLight, 1e-4);
}

// Specular sun reflection (radiance) off a water facet with normal normal.
vec3 waterSunGlitter(vec3 normal, vec3 viewDir, float alpha) {
	alpha = waterFilterRoughness(alpha, normal);
	vec3 lightDir = G.sunDir.xyz;
	vec3 halfVector = normalize(lightDir + viewDir);

	float normalDotLight = max(dot(normal, lightDir), 0.0);
	float normalDotView = max(dot(normal, viewDir), 1e-3);
	float normalDotHalf = max(dot(normal, halfVector), 0.0);
	float viewDotHalf = max(dot(viewDir, halfVector), 0.0);

	float distribution = waterGgxDistribution(normalDotHalf, alpha);
	float visibility = waterSmithVisibility(normalDotLight, normalDotView, alpha);
	float fresnel = waterFresnel(viewDotHalf);

	vec3 sunIlluminance = atmoSunIlluminanceAtGround(G.sunDir.y);
	vec3 glitter = sunIlluminance * (distribution * visibility * fresnel * normalDotLight);
	return min(glitter, vec3(400.0)) * 0.8;
}

// Distance from the camera, used to compare ray and scene depth in a projection-agnostic way.
float waterSceneDistance(vec2 uv, float deviceDepth) {
	return distance(waterWorldFromDepth(uv, deviceDepth), G.camPos.xyz);
}

// Signed gap (ray - scene) in meters at a ray sample; large negative when the sample is not on screen / sky.
float waterSsrGap(vec3 samplePos, out vec2 uv) {
	float deviceDepth;
	uv = waterProjectToScreen(samplePos, deviceDepth);
	if (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0))) || deviceDepth >= 1.0) return -1e4;

	float sceneDepth = textureLod(uSceneDepth, uv, 0.0).r;
	if (sceneDepth >= 0.99999) return -1e4;
	return distance(samplePos, G.camPos.xyz) - waterSceneDistance(uv, sceneDepth);
}

float waterSsrEdgeFade(vec2 uv) {
	vec2 border = min(uv, 1.0 - uv);
	return smoothstep(0.0, 0.08, min(border.x, border.y));
}

// Returns rgb = reflected scene colour, a = confidence (0 -> fall back to sky).
vec4 waterScreenSpaceReflection(vec3 origin, vec3 direction, float frameJitter) {
	if (direction.y < 0.01) return vec4(0.0);

	// Static per-pixel offset (interleaved gradient noise): there is no temporal resolve, so no per-frame noise.
	vec2 pixel = gl_FragCoord.xy;
	float jitter = fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));

	float rayLength = clamp(distance(origin, G.camPos.xyz) * 0.6, 15.0, 500.0);
	float previousT = 0.0;
	vec2 hitUV = vec2(0.0);

	for (int stepIndex = 0; stepIndex < SSR_LINEAR_STEPS; ++stepIndex) {
		float fraction = (float(stepIndex) + 0.5 + jitter * 0.5) / float(SSR_LINEAR_STEPS);
		float t = rayLength * fraction * fraction;
		float thickness = 0.3 + 0.04 * t;

		float gap = waterSsrGap(origin + direction * t, hitUV);
		if (gap > 0.0 && gap < thickness) {
			float lowT = previousT;
			float highT = t;
			for (int binaryIndex = 0; binaryIndex < SSR_BINARY_STEPS; ++binaryIndex) {
				float midT = 0.5 * (lowT + highT);
				float midGap = waterSsrGap(origin + direction * midT, hitUV);
				if (midGap > 0.0) highT = midT; else lowT = midT;
			}
			waterSsrGap(origin + direction * highT, hitUV);

			float confidence = waterSsrEdgeFade(hitUV) * (1.0 - float(stepIndex) / float(SSR_LINEAR_STEPS));
			confidence *= smoothstep(0.01, 0.15, direction.y);
			return vec4(textureLod(uSceneColor, hitUV, 0.0).rgb, confidence);
		}
		previousT = t;
	}
	return vec4(0.0);
}

#include "ocean_debug.glsl"

#endif
