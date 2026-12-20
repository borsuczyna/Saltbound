#version 450
// Litter, lit like the rest of the beach: sun through the heightfield and rock shadows
// (ptSunVisibility) and the shadow of the plants (sunShadowVisibility), sky or GI ambient, water
// above it.

#include "path_trace.glsl"
#include "scene_ambient.glsl"
#include "sun_shadow.glsl"
#include "litter_material.glsl"

layout(location = 0) in vec3 inWorld;
layout(location = 1) in vec3 inNormal;
layout(location = 2) in vec2 inUv;
layout(location = 3) flat in vec4 inItem;

layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outAmbient;

void main() {
	uint kind = uint(inItem.x + 0.5);
	vec3 p = inWorld;
	vec3 view = normalize(G.camPos.xyz - p);
	vec3 n = normalize(inNormal);
	// Thin pieces are seen from both sides.
	if (dot(n, view) < 0.0) {
		n = -n;
	}
	LitterMaterial m = litterMaterial(kind, inUv, p, inItem.z, inItem.w);
	vec3 sun = G.sunDir.xyz;
	float visibility = ptSunVisibility(p + n * 0.004, sun) * sunShadowVisibility(p, n);
	vec3 light = atmoSunIlluminanceAtGround(sun.y) * visibility;
	vec3 ambient = m.albedo * (giEnabled() ? giObjectIrradiance(p, n) : atmoShIrradiance(n));
	float facing = max(dot(n, sun), 0.0);
	float through = m.translucency * max(-dot(n, sun), 0.0);
	vec3 color = ambient + light * (m.albedo * (facing + through) / PBR_PI + specularGgx(n, view, sun, m.roughness, 0.04));
	vec2 uv = ptUV(p);
	float depth = max(0.0, simSandHeight(uv) + simWaterDepth(uv) - p.y);
	vec3 tr = exp(-vec3(0.6, 0.22, 0.15) * depth);
	outColor = vec4(color * tr, 1.0);
	outAmbient = sceneAmbientOutput(ambient * tr, m.albedo);
}
