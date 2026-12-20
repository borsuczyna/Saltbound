// Baked surface of every rock archetype, seen from its centre (binding 215).
//
// For each archetype one tile of ROCK_WETNESS_TILE^2 octahedral directions, the same texels as a
// wetness tile (rock_field.glsl, rockOctahedralDecode). Each texel stores the rock-local surface
// point met when marching inward along its direction and the outward local normal there. Both
// depend only on the archetype, so rock_surface_bake.comp writes them once next to the distance
// atlas and rock_wetness.comp only transforms them into the world every frame.
//
// Layout: entry (archetype * TILE^2 + texel.y * TILE + texel.x) * 2 = vec4(local point, 0),
// entry + 1 = vec4(local unit normal, 0).
#ifndef ROCK_SURFACE_GLSL
#define ROCK_SURFACE_GLSL

#include "rock_field.glsl"

#ifdef ROCK_SURFACE_WRITER
layout(std430, set=0, binding=215) writeonly buffer RockSurfaceBuffer {
#else
layout(std430, set=0, binding=215) readonly buffer RockSurfaceBuffer {
#endif
	vec4 rockSurfaceEntries[];
};

int rockSurfaceEntry(int archetype, ivec2 texel) {
	return ((archetype * ROCK_WETNESS_TILE + texel.y) * ROCK_WETNESS_TILE + texel.x) * 2;
}

#ifdef ROCK_SURFACE_WRITER

void rockStoreSurface(int archetype, ivec2 texel, vec3 local, vec3 normal) {
	int entry = rockSurfaceEntry(archetype, texel);
	rockSurfaceEntries[entry] = vec4(local, 0.0);
	rockSurfaceEntries[entry + 1] = vec4(normal, 0.0);
}

#else

vec3 rockSurfacePoint(int archetype, ivec2 texel) {
	return rockSurfaceEntries[rockSurfaceEntry(archetype, texel)].xyz;
}

vec3 rockSurfaceNormal(int archetype, ivec2 texel) {
	return rockSurfaceEntries[rockSurfaceEntry(archetype, texel) + 1].xyz;
}

#endif

#endif
