// What the litter does to the ground it lies on, in the terrain shader: the contact shadow and
// occlusion of the larger pieces near the camera (rebuilt from the scatter rule, no extra data), and
// beyond the reach of the meshes the litter becomes colour: patches of dry leaves on the soil.
//
// Requires sand_material.glsl (SandSurface).
#ifndef LITTER_GROUND_GLSL
#define LITTER_GROUND_GLSL

#include "litter_common.glsl"
#include "floor_palette.glsl"

// Shadow (x) and occlusion (y) of the twigs, husks, branches, fronds and coconuts around p.
vec2 litterContact(vec3 p, vec3 sun) {
	vec2 result = vec2(1.0);
	if (groundLitterDensity() <= 0.0 || distance(p.xz, G.camPos.xz) > litterReach(1)) {
		return result;
	}
	vec4 litter = groundLitterAt(p.xz);
	if (litter.g + litter.b + litter.a < 0.02) {
		return result;
	}
	for (int layer = 1; layer <= 2; layer++) {
		float size = litterCell(layer);
		ivec2 home = ivec2(floor(p.xz / size));
		for (int k = 0; k < 9; k++) {
			ivec2 cell = home + ivec2(k % 3, k / 3) - 1;
			LitterItem item;
			if (!litterItem(layer, cell, item) || litterTaken(item.key)) {
				continue;
			}
			vec3 bounds = litterBounds(item.kind, item.variant) * item.scale;
			vec2 axis = vec2(cos(item.yaw), -sin(item.yaw));
			mat2 basis = mat2(axis, vec2(-axis.y, axis.x));
			// Footprint of the piece, slimmer than its box: sticks and fronds are mostly air.
			vec2 radii = max(bounds.xz * (litterDrapes(item.kind) ? 0.55 : 0.8), vec2(0.01));
			vec2 q = ((p.xz - item.xz) * basis) / radii;
			float near = length(max(abs(q) - vec2(0.6), vec2(0.0))) + 0.6;
			result.y *= mix(1.0, 0.55 + 0.45 * smoothstep(0.4, 1.4, near), smoothstep(0.004, 0.03, bounds.y));
			// The shadow falls where the ray towards the sun passes over the piece.
			vec2 toward = sun.xz / max(sun.y, 0.2) * 0.6 * bounds.y;
			vec2 s = ((p.xz + toward - item.xz) * basis) / radii;
			result.x *= mix(1.0, smoothstep(0.7, 1.05, length(s)), smoothstep(0.004, 0.02, bounds.y) * 0.8);
		}
	}
	return result;
}

// Far litter as colour on the ground, fading in where the meshes of the fine litter end. The forest
// floor scans already show the litter there, so with them the patches are fewer and of their colour.
void litterPatches(inout SandSurface surface, vec2 xz, float viewDistance) {
	float density = groundLitterDensity();
	if (density <= 0.0) {
		return;
	}
	float far = smoothstep(0.7, 1.0, viewDistance / max(litterReach(0), 1.0));
	if (far <= 0.0) {
		return;
	}
	vec4 litter = groundLitterAt(xz);
	vec2 wash = textureLod(uLitterWash, groundUv(xz), 0.0).xy;
	float amount = (litter.r * (1.0 - wash.x) + 0.6 * wash.y) * density;
	float patches = smoothstep(-0.3, 0.5, sandGradientNoise(xz / 0.7 + 211.0) + 0.5 * sandGradientNoise(xz / 0.2 + 3.0));
	float scans = groundFloorStrength();
	float cover = clamp(0.55 * amount * patches, 0.0, 0.6) * far * (1.0 - 0.6 * scans);
	vec3 leaves = mix(vec3(0.45, 0.36, 0.24), vec3(0.30, 0.22, 0.15), patches);
	leaves = mix(leaves, FLOOR_TARGET[FLOOR_LITTER] * mix(1.15, 0.8, patches), scans) * mix(1.0, 0.6, surface.wetness);
	surface.albedo = mix(surface.albedo, leaves, cover);
	surface.roughness = mix(surface.roughness, 0.8, cover);
	surface.glintMask *= 1.0 - cover;
}

#endif
