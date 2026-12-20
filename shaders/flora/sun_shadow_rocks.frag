#version 450
// Rock layer of the sun shadow map: from the sun-facing proxy face, sphere-trace the instance's
// distance field along the sunlight and write the depth of the surface it meets (the surface
// lies behind the face, so depth only grows). Push constants as sun_shadow_rocks.vert.

#include "rock_field.glsl"
#include "flora_frame.glsl"
#include "sun_shadow_rocks.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 1) flat in int inInstance;

layout(depth_greater) out float gl_FragDepth;

const int SHADOW_MARCH_STEPS = 64;

void main() {
	vec3 direction = rockShadowRayDirection();
	float entry, exit;
	if (!rockBoundingInterval(inInstance, inWorldPos, direction, entry, exit)) {
		discard;
	}

	float texel = floraFrame.shadowParams.y;
	float hitDistance;
	if (!rockMarchInstance(inInstance, inWorldPos, direction, 0.0, exit, 0.0, SHADOW_MARCH_STEPS, hitDistance)) {
		discard;
	}

	vec3 hit = inWorldPos + direction * (hitDistance + 0.5 * texel);
	vec4 clip = rockShadowViewProj() * vec4(hit, 1.0);
	gl_FragDepth = clamp(clip.z, gl_FragCoord.z, 1.0);
}
