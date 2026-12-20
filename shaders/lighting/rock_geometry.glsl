// Path-tracing view of the rock field. Primary, reflection, shadow and global illumination rays
// all query the same baked distance field through shaders/common/rock_field.glsl, so every system
// sees exactly the same silhouettes.
#ifndef ROCK_GEOMETRY_GLSL
#define ROCK_GEOMETRY_GLSL

#include "rock_field.glsl"

const float PT_LIMIT = 32.0;
const int PT_SKY = 0, PT_BED = 1, PT_ROCK = 2, PT_SAND = 3, PT_WATER = 4;

struct PathHit {
	float t;
	int kind;
	vec3 normal;
};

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

// Closest rock along the ray, if nearer than the current hit.
void ptRock(inout PathHit h, vec3 o, vec3 d) {
	float hitDistance;
	vec3 hitNormal;
	int hitIndex;
	if (rockRayIntersect(o, d, h.t, hitDistance, hitNormal, hitIndex) && hitDistance > 0.003) {
		h = PathHit(hitDistance, PT_ROCK, hitNormal);
	}
}

// Soft visibility through every rock (1 = unblocked).
float ptRockVisibility(vec3 o, vec3 d) {
	return rockSunVisibility(o, d);
}

#endif
