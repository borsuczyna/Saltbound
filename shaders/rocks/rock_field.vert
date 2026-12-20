#version 450
// Proxy geometry of the rock field: one oriented box per instance (36 vertices) around the
// archetype's local bounds (rockLocalBounds). rock_field.frag sphere-traces the baked distance
// field inside it. Two passes shade every covered pixel exactly once:
//   pass 0 (camera outside the near-plane padded box): only the faces turned towards the camera,
//          so the traced surface always lies behind the fragment (conservative depth, early-Z);
//   pass 1 (camera inside or almost inside): only the far faces, shaded by rock_field_inside.frag.
// All other faces collapse to a degenerate point. The boxes take the TAA jitter, so the interpolated
// position of a fragment, and with it the traced ray, lies on the jittered ray of its pixel.
//
// Push constants: p0.x = pass (0 outside, 1 inside).
// Draw: 36 vertices x ROCK_MAX_INSTANCES instances per pass, no vertex buffers, cull mode none.

#include "rock_field.glsl"
#include "screen_jitter.glsl"

layout(location = 0) out vec3 outWorldPos;
layout(location = 1) flat out int outInstance;

const float NEAR_PLANE_PADDING = 0.35;

// Corner (0..7, bits = x, y, z) of the cube for each triangle vertex, outward winding per face.
const int CUBE_CORNERS[36] = int[36](
	1, 3, 7, 1, 7, 5,   // +x
	0, 4, 6, 0, 6, 2,   // -x
	2, 6, 7, 2, 7, 3,   // +y
	0, 1, 5, 0, 5, 4,   // -y
	4, 5, 7, 4, 7, 6,   // +z
	0, 2, 3, 0, 3, 1    // -z
);

void main() {
	int instance = gl_InstanceIndex;
	outInstance = instance;
	outWorldPos = vec3(0.0);
	gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
	if (instance >= rockCount()) {
		return;
	}

	vec3 lower, upper;
	rockLocalBounds(rockArchetypeIndex(instance), lower, upper);
	vec3 cameraLocal = rockToLocal(instance, G.camPos.xyz);
	vec3 outsideBox = max(max(lower - cameraLocal, cameraLocal - upper), vec3(0.0));
	bool cameraOutside = length(outsideBox) * rockScale(instance) > NEAR_PLANE_PADDING;
	bool insidePass = pc.p0.x > 0.5;
	if (cameraOutside == insidePass) {
		return;
	}

	// Face 2k is the +axis face, 2k + 1 the -axis face of axis k.
	int face = gl_VertexIndex / 6;
	int axis = face / 2;
	bool positiveFace = (face & 1) == 0;
	bool facesCamera = positiveFace ? cameraLocal[axis] > upper[axis] : cameraLocal[axis] < lower[axis];
	if (cameraOutside != facesCamera) {
		return;
	}

	int corner = CUBE_CORNERS[gl_VertexIndex];
	vec3 local = mix(lower, upper, vec3(corner & 1, (corner >> 1) & 1, (corner >> 2) & 1));
	vec3 worldPos = rockToWorld(instance, local);
	outWorldPos = worldPos;
	gl_Position = taaJitterClip(G.viewProj * vec4(worldPos, 1.0));
}
