// Held sand clumps: a block of sand cut out of the detail window and carried by the player.
// OWNER: clump system (shaders/sim/sand_clump*.comp, shaders/terrain/sand_clump.*).
// The layout below is the shared contract; the owner may extend it, but must keep the
// binding numbers and the visibility function signature.
#ifndef SAND_CLUMP_GLSL
#define SAND_CLUMP_GLSL

#include "bindings.glsl"

const int SAND_CLUMP_CAPACITY = 4;
// Texels per side of each layer of iClumpSurface / uClumpSurface.
const int SAND_CLUMP_SURFACE_SIZE = 128;

struct SandClump {
	vec4 position;    // xyz world centre of the clump base, w = state (0 free, 1 held, 2 released)
	vec4 orientation; // unit quaternion
	vec4 shape;       // x = radius / half extent x, y = half extent z, z = thickness, w = shape kind
	vec4 velocity;    // xyz (m/s), w = owner defined
	vec4 extra;       // owner defined
};

#ifdef SAND_CLUMP_WRITABLE
layout(std430, set=0, binding=99) buffer SandClumps {
#else
layout(std430, set=0, binding=99) readonly buffer SandClumps {
#endif
	ivec4 control;    // owner defined (held clump, previous button ...)
	SandClump clump[SAND_CLUMP_CAPACITY];
	uint words[256];
} sandClumps;

// Sun visibility through held clumps at a world position (1 = unshadowed).
float sandClumpSunVisibility(vec3 worldPos, vec3 sunDir) {
	return 1.0;
}

#endif
