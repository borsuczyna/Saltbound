#version 450
// Litter meshes, pulled from uLitterMeshes for the instances litter_cull gathered. One indirect draw
// per mesh, p0.x = mesh. Draped pieces lie on the plane of their supports and sag gently into the
// dips under them, vertex by vertex (litter_place.glsl).

#include "litter_common.glsl"
#include "sand_relief.glsl"
#include "screen_jitter.glsl"

layout(location = 0) out vec3 outWorld;
layout(location = 1) out vec3 outNormal;
layout(location = 2) out vec2 outUv;
layout(location = 3) flat out vec4 outItem; // kind, variant, wetness, seed

void main() {
	uint mesh = uint(pc.p0.x + 0.5);
	uint base = (mesh * LITTER_MAX_PER_MESH + uint(gl_InstanceIndex)) * LITTER_INSTANCE_VEC4;
	vec4 a = uLitterDraw.instances[base];
	vec4 q = uLitterDraw.instances[base + 1u];
	vec4 c = uLitterDraw.instances[base + 2u];
	vec4 d = uLitterDraw.instances[base + 3u];
	vec4 v0 = uLitterMeshes.vertices[gl_VertexIndex * 2];
	vec4 v1 = uLitterMeshes.vertices[gl_VertexIndex * 2 + 1];
	vec3 world = a.xyz + litterRotate(q, v0.xyz * a.w);
	vec3 normal = litterRotate(q, v1.xyz);
	if (abs(c.w - 1.0) < 0.5) {
		// Follows the ground where it is close under the plane, never through it, and sags at
		// most d.y into a dip or a hole.
		float draped = sandSurfaceHeight(world.xz) + d.x + v0.y * a.w;
		world.y = max(draped, world.y - d.y);
	}
	outWorld = world;
	outNormal = normal;
	outUv = vec2(v0.w, v1.w);
	outItem = vec4(c.xyz, fract(a.x * 3.17 + a.z * 1.31));
	gl_Position = G.viewProj * vec4(world, 1.0);
	gl_Position = taaJitterClip(gl_Position);
}
