// Analytic shoreline rock: a union of three ellipsoids shared by primary, reflection, shadow and
// global illumination rays, so every system sees exactly the same silhouette.
#ifndef ROCK_GEOMETRY_GLSL
#define ROCK_GEOMETRY_GLSL

#include "bindings.glsl"

const float PT_LIMIT = 32.0;
const int PT_SKY = 0, PT_BED = 1, PT_ROCK = 2, PT_SAND = 3, PT_WATER = 4;

const int ROCK_LOBE_COUNT = 3;
const vec3 ROCK_LOBE_OFFSETS[ROCK_LOBE_COUNT] = vec3[](
	vec3(0.0, 0.0, 0.0),
	vec3(0.49, -0.10, 0.22),
	vec3(-0.31, 0.14, -0.19)
);
const vec3 ROCK_LOBE_RADII[ROCK_LOBE_COUNT] = vec3[](
	vec3(0.91, 0.66, 0.78),
	vec3(0.67, 0.49, 0.59),
	vec3(0.60, 0.61, 0.52)
);

struct PathHit {
	float t;
	int kind;
	vec3 normal;
};

bool rockEnabled() {
	return G.rock.w > 0.5;
}

void ptEllipsoid(inout PathHit h, vec3 o, vec3 d, vec3 centre, vec3 radii, int kind) {
	vec3 p = (o - centre) / radii;
	vec3 v = d / radii;
	float a = dot(v,v), b = dot(p,v);
	float delta = b*b - a*(dot(p,p) - 1.0);
	if (delta <= 0.0) return;
	float t = (-b - sqrt(delta)) / a;
	if (t <= 0.003 || t >= h.t) return;
	h = PathHit(t, kind, normalize((p+t*v)/radii));
}

void ptRock(inout PathHit h, vec3 o, vec3 d) {
	if (!rockEnabled()) return;
	for (int lobe = 0; lobe < ROCK_LOBE_COUNT; lobe++) {
		ptEllipsoid(h, o, d, G.rock.xyz + ROCK_LOBE_OFFSETS[lobe], ROCK_LOBE_RADII[lobe], PT_ROCK);
	}
}

float ptRockVisibility(vec3 o, vec3 d) {
	if (!rockEnabled()) return 1.0;
	PathHit h = PathHit(PT_LIMIT, PT_SKY, vec3(0));
	ptRock(h,o,d);
	return h.kind == PT_SKY ? 1.0 : 0.0;
}

// Height of the upper rock surface above world XZ, or -1e4 where no lobe covers it. The rock is
// treated as solid below its top, which is how the heightfield global illumination sees it.
float rockTopHeight(vec2 worldXZ) {
	float top = -1.0e4;
	if (!rockEnabled()) return top;

	for (int lobe = 0; lobe < ROCK_LOBE_COUNT; lobe++) {
		vec3 centre = G.rock.xyz + ROCK_LOBE_OFFSETS[lobe];
		vec3 radii = ROCK_LOBE_RADII[lobe];
		vec2 local = (worldXZ - centre.xz) / radii.xz;
		float inside = 1.0 - dot(local, local);
		if (inside > 0.0) {
			top = max(top, centre.y + radii.y * sqrt(inside));
		}
	}

	return top;
}

#endif
