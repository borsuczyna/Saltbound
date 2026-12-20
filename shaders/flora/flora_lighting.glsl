// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/world/flora/flora.wgsl (flora_crown, flora_light)
//
// Light on a plant: the sun through the shadow map (plants and rocks), the heightfield's shadow
// (per instance, from the culling pass) and the crown's own shade where the map does not reach;
// leaves lit from both sides and glowing when seen against the sun; sky and ground light from the
// global illumination clipmap (or the sky harmonics), dimmed inside the crown and under the
// canopy; a waxy sheen. Backlit leaves glow: diffuse transmission through the blade plus a
// forward-scattered lobe round the sun. Returns the radiance and its indirect share (screen AO).
#ifndef FLORA_LIGHTING_GLSL
#define FLORA_LIGHTING_GLSL

#include "flora_material.glsl"
#include "flora_canopy.glsl"
#include "sun_shadow.glsl"
#include "gi_lookup.glsl"
#include "pbr.glsl"

struct FloraLight {
	vec3 radiance;
	vec3 indirect;         // diffuse indirect share, albedo applied (screen-space AO scales it)
};

// How much sun reaches a point of a crown through the crown itself (x) and how much sky (y): the
// side towards the sun is lit, the far side and the inside lie in the crown's own shade.
vec2 floraCrownShade(vec3 position, vec4 crown, vec3 sunDirection) {
	if (crown.w <= 0.0) {
		return vec2(1.0);
	}

	vec3 relative = (position - crown.xyz) / max(crown.w, 0.1);
	float side = dot(relative, sunDirection);
	float depth = length(relative);
	return vec2(mix(0.18, 1.0, smoothstep(-0.55, 0.45, side + 0.35 * (depth - 0.7))), mix(0.45, 1.0, smoothstep(0.2, 1.0, depth)));
}

// Diffuse light from the sky and the ground around (irradiance / pi). The clipmap knows the
// terrain's shade near the sand; high in a crown the open sky takes over.
vec3 floraAmbient(vec3 position, vec3 normal) {
	if (!giEnabled()) {
		return atmoShIrradiance(normal);
	}

	float sand = simSandHeight(simUv(position.xz));
	float lifted = smoothstep(1.0, 5.0, position.y - sand);
	return mix(giObjectIrradiance(position, normal), atmoShIrradiance(normal), lifted);
}

FloraLight floraLight(FloraSurface surface, vec3 position, vec3 viewDir, vec4 crown, bool trunk, float occlusion, float terrainShadow) {
	vec3 normal = surface.normal;
	vec3 sunDirection = normalize(G.sunDir.xyz);
	float normalDotLight = dot(normal, sunDirection);

	vec2 crownShade = floraCrownShade(position, crown, sunDirection);
	if (trunk) {
		// Inside the crown the trunk is in shade.
		float inside = 1.0 - smoothstep(0.6, 1.0, length(position - crown.xyz) / max(crown.w, 0.1));
		crownShade = vec2(mix(1.0, crownShade.x * 0.6, inside), mix(1.0, 0.55, inside));
	}
	// The shadow map holds the crown's own shade near the camera: there the estimate only softens it.
	float mapCoverage = sunShadowMapCoverage(position);
	float crownSun = mix(crownShade.x, 1.0, 0.75 * mapCoverage);

	vec3 towardsLight = (normalDotLight >= 0.0 || !surface.leaf) ? normal : -normal;
	float visibility = sunShadowVisibility(position, towardsLight) * terrainShadow * crownSun;
	vec3 sunLight = atmoSunIlluminanceAtGround(sunDirection.y) * visibility * smoothstep(-0.03, 0.06, sunDirection.y);

	// The lit face reflects; a face turned away from the sun shows the light diffused through
	// the blade. Relief hollows of bark and fibre see less of it.
	float front = max(normalDotLight, 0.0) * mix(1.0, surface.cavity, 0.5);
	float back = surface.leaf ? max(-normalDotLight, 0.0) : 0.0;
	vec3 color = (surface.albedo * front + surface.transmit * back) / FLORA_PI * sunLight;
	// Looking towards the sun through the leaves: the light comes through concentrated, a wide
	// glow and a bright core round the sun (thin blades scatter mostly forwards).
	float forwardCos = max(dot(-viewDir, sunDirection), 0.0);
	float backlit = 1.0 - smoothstep(-0.25, 0.15, normalDotLight);
	float forward = surface.leaf ? (0.5 * pow(forwardCos, 4.0) + 1.6 * pow(forwardCos, 24.0)) * backlit : 0.0;
	color += surface.transmit * sunLight * forward / FLORA_PI;

	// Sky above, ground below; the back of a leaf passes on what reaches its other side.
	float open = crownShade.y * floraSkyOpenness(position) * occlusion * surface.cavity;
	vec3 ambientFront = floraAmbient(position, normal);
	vec3 ambientBack = surface.leaf ? floraAmbient(position, -normal) : vec3(0.0);
	vec3 indirect = (surface.albedo * ambientFront + surface.transmit * ambientBack) * open;
	color += indirect;

	// A waxy skin catches the sun and the sky.
	const float f0 = 0.04;
	float normalDotView = max(dot(normal, viewDir), 0.04);
	color += sunLight * specularGgx(normal, viewDir, sunDirection, surface.roughness, f0) * surface.cavity;
	vec3 reflection = reflect(-viewDir, normal);
	float fresnel = fresnelSchlickRoughness(normalDotView, f0, surface.roughness);
	vec3 sky = atmoSkyRadiance(normalize(vec3(reflection.x, max(reflection.y, 0.02), reflection.z)));
	color += fresnel * sky * open * smoothstep(-0.25, 0.15, reflection.y);

	FloraLight light;
	light.radiance = color;
	light.indirect = indirect;
	return light;
}

#endif
