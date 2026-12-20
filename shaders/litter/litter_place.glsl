// Puts a litter item onto the drawn surface: the sand or soil as the terrain shows it (the surface of
// the simulation plus the meso relief of beach_height.glsl), below new sand where the beach grew over
// it. Stiff pieces lie on the plane through the ground under their ends; draped ones (leaflets,
// fronds) follow the ground vertex by vertex in litter.vert.
//
// The three vec4 of a drawn item: (position, scale), rotation, (kind, variant, wetness, mode).
// Mode 0: stiff, position is the mesh origin. Mode 1: draped, position.y is the offset over the
// surface. Mode 2: a body or a thrown piece (from the CPU), position is the mesh origin.
#ifndef LITTER_PLACE_GLSL
#define LITTER_PLACE_GLSL

#include "sand_meso.glsl"
#include "sand_relief_surface.glsl"
#include "beach_height.glsl"
#include "litter_common.glsl"

#define LITTER_STIFF 0.0
#define LITTER_DRAPED 1.0
#define LITTER_LOOSE 2.0

struct LitterPose {
	vec4 a;      // (position, scale)
	vec4 q;      // rotation
	vec4 c;      // (kind, variant, wetness, mode)
	vec3 centre; // world centre of the bounds, for culling and picking
	vec3 bounds; // half extents in metres (x half length, y height, z half width)
};

float litterWetness(vec2 uv) {
	return max(simSandState(uv).x * 0.8, smoothstep(0.0005, 0.01, simWaterDepth(uv)));
}

bool litterPlace(LitterItem item, out LitterPose pose) {
	vec2 uv = groundUv(item.xz);
	if (!uvInDomain(uv)) {
		return false;
	}
	float bed = sandSurfaceHeight(item.xz);
	if (bed < -0.35) {
		return false;
	}
	vec3 bounds = litterBounds(item.kind, item.variant) * item.scale;
	// New sand covers what lay on the old surface.
	float cover = max(0.0, bed - textureLod(uRestHeight, uv, 0.0).r - 0.002);
	if (cover > max(bounds.y, 0.006) * 1.2) {
		return false;
	}
	float shift = sandDisplacement(item.xz, G.camPos.xz) - cover;
	vec4 yaw = litterYawQuat(item.yaw);
	pose.bounds = bounds;
	pose.c = vec4(float(item.kind), float(item.variant), litterWetness(uv), LITTER_STIFF);
	if (litterDrapes(item.kind)) {
		pose.a = vec4(item.xz.x, shift + 0.002, item.xz.y, item.scale);
		pose.q = yaw;
		pose.c.w = LITTER_DRAPED;
		pose.centre = vec3(item.xz.x, bed + shift + 0.5 * bounds.y, item.xz.y);
		return true;
	}
	vec2 along = litterRotate(yaw, vec3(1.0, 0.0, 0.0)).xz;
	vec2 across = litterRotate(yaw, vec3(0.0, 0.0, 1.0)).xz;
	float x0 = sandSurfaceHeight(item.xz - along * bounds.x);
	float x1 = sandSurfaceHeight(item.xz + along * bounds.x);
	float z0 = sandSurfaceHeight(item.xz - across * bounds.z);
	float z1 = sandSurfaceHeight(item.xz + across * bounds.z);
	vec2 slope = along * (x1 - x0) / (2.0 * max(bounds.x, 1e-3)) + across * (z1 - z0) / (2.0 * max(bounds.z, 1e-3));
	vec3 normal = normalize(vec3(-slope.x, 1.0, -slope.y));
	float base = max(bed, 0.2 * (bed + x0 + x1 + z0 + z1));
	pose.a = vec4(item.xz.x, base + shift, item.xz.y, item.scale);
	pose.q = litterQuatMul(litterTiltQuat(normal), yaw);
	pose.centre = pose.a.xyz + litterRotate(pose.q, vec3(0.0, 0.5 * bounds.y, 0.0));
	return true;
}

#endif
