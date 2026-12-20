#version 450
// Litter meshes, pulled from uLitterMeshes for the instances litter_cull gathered. One indirect draw
// per mesh, p0.x = mesh. Draped pieces follow the ground vertex by vertex.

#include "litter_common.glsl"
#include "sand_relief.glsl"

layout(location = 0) out vec3 outWorld;
layout(location = 1) out vec3 outNormal;
layout(location = 2) out vec2 outUv;
layout(location = 3) flat out vec4 outItem; // kind, variant, wetness, seed

void main() {
	uint mesh = uint(pc.p0.x + 0.5);
	uint base = (mesh * LITTER_MAX_PER_MESH + uint(gl_InstanceIndex)) * 3u;
	vec4 a = uLitterDraw.instances[base];
	vec4 q = uLitterDraw.instances[base + 1u];
	vec4 c = uLitterDraw.instances[base + 2u];
	vec4 v0 = uLitterMeshes.vertices[gl_VertexIndex * 2];
	vec4 v1 = uLitterMeshes.vertices[gl_VertexIndex * 2 + 1];
	vec3 local = litterRotate(q, v0.xyz * a.w);
	vec3 normal = litterRotate(q, v1.xyz);
	vec3 world;
	if (abs(c.w - 1.0) < 0.5) {
		vec2 xz = a.xz + local.xz;
		world = vec3(xz.x, sandSurfaceHeight(xz) + a.y + local.y, xz.y);
		normal = litterRotate(litterTiltQuat(sandSurfaceNormal(xz)), normal);
	} else {
		world = a.xyz + local;
	}
	outWorld = world;
	outNormal = normal;
	outUv = vec2(v0.w, v1.w);
	outItem = vec4(c.xyz, fract(a.x * 3.17 + a.z * 1.31));
	gl_Position = G.viewProj * vec4(world, 1.0);
	gl_Position.xy += G.misc.yz * gl_Position.w;
}
