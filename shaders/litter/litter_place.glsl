// Puts a litter item onto the drawn surface: the sand or soil as the terrain shows it (the surface of
// the simulation plus the meso relief of beach_height.glsl), below new sand where the beach grew over
// it. Every piece lies on the plane of its supports (litter_support.glsl); draped ones (leaflets,
// fronds) also sag gently into the dips under them, vertex by vertex in litter.vert, never by more
// than a few centimetres: a frond over a hole stays a frond, it does not fold into it.
//
// The four vec4 of a drawn item: (mesh origin, scale), rotation, (kind, variant, wetness, mode),
// drape. Mode 0: stiff. Mode 1: draped, drape = (height of the mesh base over the surface, deepest
// sag below the plane, 0, 0). Mode 2: a body or a thrown piece (from the CPU).
#ifndef LITTER_PLACE_GLSL
#define LITTER_PLACE_GLSL

#include "sand_meso.glsl"
#include "sand_relief_surface.glsl"
#include "beach_height.glsl"
#include "litter_common.glsl"
#include "litter_support.glsl"

#define LITTER_STIFF 0.0
#define LITTER_DRAPED 1.0
#define LITTER_LOOSE 2.0

// Deepest a draped piece sags below the plane of its supports (m): a leaflet hardly, a frond's
// leaflets a little.
#define LITTER_LEAFLET_SAG 0.015
#define LITTER_FROND_SAG 0.05

struct LitterPose {
	vec4 a;      // (mesh origin, scale)
	vec4 q;      // rotation
	vec4 c;      // (kind, variant, wetness, mode)
	vec4 d;      // drape (mode 1), else 0
	vec3 centre; // world centre of the bounds, for culling and picking
	vec3 bounds; // half extents in metres (x half length, y height, z half width)
	vec2 along;  // axes of the piece on the ground (unit, xz)
	vec2 across;
	LitterSupport support;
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
	pose.d = vec4(0.0);
	pose.along = litterRotate(yaw, vec3(1.0, 0.0, 0.0)).xz;
	pose.across = litterRotate(yaw, vec3(0.0, 0.0, 1.0)).xz;
	pose.support = litterSupport(item.xz, pose.along, pose.across, bounds, bed);
	vec2 slope = pose.support.slope;
	vec3 normal = normalize(vec3(-slope.x, 1.0, -slope.y));
	pose.a = vec4(item.xz.x, pose.support.height + shift, item.xz.y, item.scale);
	pose.q = litterQuatMul(litterTiltQuat(normal), yaw);
	pose.centre = pose.a.xyz + litterRotate(pose.q, vec3(0.0, 0.5 * bounds.y, 0.0));
	if (litterDrapes(item.kind)) {
		pose.a.y += 0.002;
		pose.c.w = LITTER_DRAPED;
		pose.d = vec4(shift + 0.002, item.kind == LITTER_FROND ? LITTER_FROND_SAG : LITTER_LEAFLET_SAG, 0.0, 0.0);
	}
	return true;
}

#endif
