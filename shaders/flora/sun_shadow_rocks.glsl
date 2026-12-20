// Projection a rock layer of the sun shadow map is drawn with, from the push constants
// (rock_shadow.rs): p0..p3 are the columns of world -> shadow clip space.
#ifndef SUN_SHADOW_ROCKS_GLSL
#define SUN_SHADOW_ROCKS_GLSL

#include "bindings.glsl"

mat4 rockShadowViewProj() {
	return mat4(pc.p0, pc.p1, pc.p2, pc.p3);
}

// Direction the sunlight travels in this projection (unit). Depth grows along it, so it is the
// normalised depth row of the orthographic matrix: the quantised sun the layer was fitted to.
vec3 rockShadowRayDirection() {
	return normalize(vec3(pc.p0.z, pc.p1.z, pc.p2.z));
}

#endif
