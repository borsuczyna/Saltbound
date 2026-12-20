#version 450
#include "atmosphere.glsl"
#include "handful.glsl"
#include "path_trace.glsl"
#include "sand_noise.glsl"
layout(location=0) in vec2 local;
layout(location=1) flat in vec4 centreRadius;
layout(location=2) flat in vec2 wetSeed;
layout(location=0) out vec4 outColor;

void main() {
	vec2 p = local * centreRadius.w;
	float pixel = max(length(dFdx(p)), length(dFdy(p)));
	vec2 uv = p * 360.0 + wetSeed.y;
	float grit = mix(sandGradientNoise(uv), 0.0, smoothstep(0.001, 0.004, pixel));
	float r2 = dot(local,local);
	if (r2 > min(1.0, 0.92 + 0.09 * grit)) discard;
	vec3 sphere = vec3(local, sqrt(max(0.0, 1.0 - r2)));
	mat3 basis = transpose(mat3(G.view));
	vec3 world = centreRadius.xyz + basis * sphere * centreRadius.w;
	vec4 clip = G.viewProj * vec4(world, 1.0);
	gl_FragDepth = clip.z / clip.w;

	vec3 normal = normalize(basis * sphere + 0.32 * ballSample(wetSeed.y));
	vec3 ambient = atmoShIrradiance(normal);
	if (ptEnabled()) {
		// Start outside the aggregate proxy to avoid hitting our own scoop.
		vec3 away = normalize(world - G.camPos.xyz);
		ambient = ptDiffuse(world - away * 0.035,normal,3.0);
	}
	vec3 light = ambient
		+ atmoSunIlluminanceAtGround(G.sunDir.y) * ptRockVisibility(world,G.sunDir.xyz) * max(dot(normal, G.sunDir.xyz), 0.0) / 3.141593;
	vec3 sand = mix(vec3(0.62,0.51,0.40), vec3(0.36,0.28,0.20), wetSeed.x);
	float variation = 0.94 + 0.24 * grit + 0.11 * (fract(wetSeed.y * 0.618) - 0.5);
	outColor = vec4(sand * light * variation, 1.0);
}
