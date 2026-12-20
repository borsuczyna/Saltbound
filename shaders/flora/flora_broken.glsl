// Plants that fell apart this frame (binding 206). flora_ground.comp appends every shrub or grass
// tussock near the camera whose ground was dug away from under it; the CPU reads the list back a
// couple of frames later and lets the plant fall apart into pieces, one body per stem with its
// leaves or per clump of blades (src/world/ground_cover/plant_debris.rs). The count is cleared
// before the ground pass (src/renderer/flora/broken.rs).
//
// Entry, four vec4: (foot now, scale), rotation (model -> world), (model, seed bits, instance, 1),
// (direction towards the hole xz, 0, 0).
#ifndef FLORA_BROKEN_GLSL
#define FLORA_BROKEN_GLSL

#include "bindings.glsl"

#define FLORA_BROKEN_SLOTS 16u
#define FLORA_BROKEN_VEC4 4u

layout(std430, set=0, binding=206) buffer FloraBrokenBuffer {
	uvec4 floraBrokenCount;  // x: plants that asked for a slot this frame (may exceed the slots)
	vec4 floraBroken[FLORA_BROKEN_SLOTS * FLORA_BROKEN_VEC4];
};

#endif
