// Granular sand particles: released clumps, spills and sand sliding over rocks.
// OWNER: particle system (shaders/sim/sand_particles*.comp, shaders/terrain/sand_particle.*).
// The layout below is the shared contract; the owner may extend SandParticle.extra and the
// control block, but must keep the buffer bindings and the visibility function signature.
#ifndef SAND_PARTICLES_GLSL
#define SAND_PARTICLES_GLSL

#include "bindings.glsl"

struct SandParticle {
	vec4 position;  // xyz world (m), w = sand volume carried (m^3), 0 = free slot
	vec4 velocity;  // xyz (m/s), w = state (see SAND_PARTICLE_STATE_*)
	vec4 extra;     // owner defined (moisture, age, contact normal ...)
};

const float SAND_PARTICLE_STATE_FREE = 0.0;
const float SAND_PARTICLE_STATE_FLYING = 1.0;
const float SAND_PARTICLE_STATE_SLIDING = 2.0;
const float SAND_PARTICLE_STATE_RESIDUE = 3.0;

#ifdef SAND_PARTICLES_WRITABLE
layout(std430, set=0, binding=97) buffer SandParticles {
#else
layout(std430, set=0, binding=97) readonly buffer SandParticles {
#endif
	SandParticle particle[];
} sandParticles;

// Control block (4 KiB). Owner defined beyond the documented fields.
#ifdef SAND_PARTICLES_WRITABLE
layout(std430, set=0, binding=98) buffer SandParticleControl {
#else
layout(std430, set=0, binding=98) readonly buffer SandParticleControl {
#endif
	uint capacity;      // written by the CPU at start-up
	uint emitHead;      // ring-buffer cursor for new particles
	uint aliveCount;
	uint reserved;
	uvec4 drawIndirect; // vertexCount, instanceCount, firstVertex, firstInstance
	vec4 bounds[8];     // owner defined (e.g. occupied sphere bounds for shadows)
	uint words[1000];
} sandParticleControl;

// Sun visibility through airborne / sliding sand at a world position (1 = unshadowed).
float sandParticleSunVisibility(vec3 worldPos, vec3 sunDir) {
	return 1.0;
}

#endif
