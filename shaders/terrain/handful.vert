#version 450
#include "bindings.glsl"
#include "handful.glsl"

layout(location=0) out vec2 local;
layout(location=1) flat out vec4 centreRadius;
layout(location=2) flat out vec2 wetSeed;
const vec2 corners[6] = vec2[6](vec2(-1,-1),vec2(1,-1),vec2(-1,1),
	vec2(-1,1),vec2(1,-1),vec2(1,1));

void main() {
	int index = gl_InstanceIndex / 12;
	int grain = gl_InstanceIndex % 12;
	Parcel p = hand.parcel[index];
	if (p.point.w <= 0.0) {
		gl_Position = vec4(2.0,2.0,2.0,1.0);
		return;
	}
	float radius = sphereRadius(p.point.w);
	vec3 offset = ballSample(float(gl_InstanceIndex) + 171.0);
	// A solid core plus smaller irregular lobes travelling with each parcel.
	float scale = grain == 0 ? 0.94 : 0.32 + 0.18 * offset.y;
	vec3 centre = p.point.xyz + (grain == 0 ? vec3(0.0) : offset * radius * 1.17);
	centreRadius = vec4(centre, scale * radius);
	wetSeed = vec2(p.motion.w, float(gl_InstanceIndex));
	local = corners[gl_VertexIndex];
	vec3 world = centre + transpose(mat3(G.view)) * vec3(local * centreRadius.w, 0.0);
	vec4 clip = G.viewProj * vec4(world,1.0);
	clip.xy += G.misc.yz * clip.w;
	gl_Position = clip;
}
