#version 450
// Rock field into the rock layer of the sun shadow map: one proxy box per instance (as
// rock_field.vert), only the faces turned towards the sun; sun_shadow_rocks.frag marches the
// distance field away from the sun and writes the depth of the surface.
// Draw: 36 vertices x ROCK_MAX_INSTANCES instances, cull mode none.

#include "rock_field.glsl"
#include "flora_frame.glsl"

layout(location = 0) out vec3 outWorldPos;
layout(location = 1) flat out int outInstance;

// Corner (0..7, bits = x, y, z) of the cube for each triangle vertex, outward winding per face.
const int CUBE_CORNERS[36] = int[36](
	1, 3, 7, 1, 7, 5,
	0, 4, 6, 0, 6, 2,
	2, 6, 7, 2, 7, 3,
	0, 1, 5, 0, 5, 4,
	4, 5, 7, 4, 7, 6,
	0, 2, 3, 0, 3, 1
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
	vec3 sunLocal = rockDirectionToLocal(instance, normalize(G.sunDir.xyz));
	int face = gl_VertexIndex / 6;
	int axis = face / 2;
	bool positiveFace = (face & 1) == 0;
	bool facesSun = positiveFace ? sunLocal[axis] > 0.0 : sunLocal[axis] < 0.0;
	if (!facesSun) {
		return;
	}

	int corner = CUBE_CORNERS[gl_VertexIndex];
	vec3 local = mix(lower, upper, vec3(corner & 1, (corner >> 1) & 1, (corner >> 2) & 1));
	vec3 worldPos = rockToWorld(instance, local);
	outWorldPos = worldPos;
	gl_Position = floraFrame.shadowViewProj * vec4(worldPos, 1.0);
}
