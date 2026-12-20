// Clump sand surface, vertex stage: the box of a clump's density grid (36 vertices, one instance
// per field slot, gl_InstanceIndex = slot). The fragment stage ray-marches the merged sand surface
// inside it. Collapses outside the clip volume while the slot has no held or landing clump.
// Push constants: none.
#version 450

#include "bindings.glsl"
#include "sand_clump.glsl"
#include "screen_jitter.glsl"

layout(location = 0) out vec3 outWorldPos;
layout(location = 1) flat out int outSlot;

// Per pair of opposite faces: the fixed axis, then the two axes spanning the face.
const ivec3 FACE_AXES[3] = ivec3[3](ivec3(0, 1, 2), ivec3(1, 0, 2), ivec3(2, 0, 1));
const vec2 FACE_CORNERS[6] = vec2[6](
	vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
	vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0)
);

void main() {
	int slot = gl_InstanceIndex;
	SandClump clump = sandClumps.clump[slot];
	outSlot = slot;
	if (!sandClumpHasField(clump)) {
		gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
		outWorldPos = vec3(0.0);
		return;
	}

	int face = gl_VertexIndex / 6;
	ivec3 axes = FACE_AXES[face / 2];
	vec2 corner = FACE_CORNERS[gl_VertexIndex % 6];
	vec3 unit;
	unit[axes.x] = float(face % 2);
	unit[axes.y] = corner.x;
	unit[axes.z] = corner.y;

	float size = clump.grid.w * float(SAND_CLUMP_FIELD_SIZE);
	vec3 worldPos = clump.grid.xyz + unit * size;
	vec4 clipPos = G.viewProj * vec4(worldPos, 1.0);
	clipPos = taaJitterClip(clipPos);

	outWorldPos = worldPos;
	gl_Position = clipPos;
}
