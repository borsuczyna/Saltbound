// Granular sand particles: released clumps, spills and sand sliding over rocks.
// OWNER: particle system (shaders/sim/sand_particle*.comp, shaders/terrain/sand_particle.*).
// The layout below is the shared contract; the owner may extend SandParticle.extra and the
// control block, but must keep the buffer bindings and the visibility function signature.
//
// Lifetime of a particle (see docs/sand_architecture.md, "Particles"):
//   HELD     a grain of a held clump (sand_clump_grains.comp moves it towards the hold point);
//            the particle passes keep it alive but give it no physics. Releasing the clump only
//            flips the state to FLYING, keeping position and velocity;
//   FLYING   ballistic flight with air / water drag, collides with the sand surface and the rock;
//   SLIDING  moves on a surface (rock or sand) as part of a shallow granular layer;
//   RESIDUE  came to rest on the rock and stays as a thin persistent layer (population capped);
//   on SAND a resting particle deposits its volume into the heightfield and frees its slot.
//
// Emission rule for other systems: emit (sandParticleAllocate + sandParticleEmit) BEFORE
// ParticleSystem::record in the frame. Every frame the particle system compacts the survivors
// into slots [0, alive) and sets emitHead = alive, so new particles are appended after them.
#ifndef SAND_PARTICLES_GLSL
#define SAND_PARTICLES_GLSL

#include "bindings.glsl"

struct SandParticle {
	vec4 position;  // xyz world (m), w = sand volume carried (m^3), 0 = free slot
	vec4 velocity;  // xyz (m/s), w = state (see SAND_PARTICLE_STATE_*)
	vec4 extra;     // x = moisture (0..1, set at emission); yzw owner defined (age, contact normal ...)
	vec4 tag;       // persistent identity, survives compaction: x = owning clump slot + 1 (0 = none),
	                // y = grain index in that clump, z = bit 0: the emitter set the material anchor
	                // (extra.zw), bits 1-10: soil share of the grain in 1/1023 (sandParticleTagZ),
	                // w = serial of the owning clump's cut
};

// Owner layout of SandParticle.extra (all zero at emission):
//   y = packHalf2x16(age (s), rest time (s)) as float bits; 0 bits = not yet initialised
//   z, w = world XZ where the particle was born (material anchor: colour mottling and speckle);
//          written by the first simulation frame unless the emitter supplied it (tag.z = 1)

const float SAND_PARTICLE_STATE_FREE = 0.0;
const float SAND_PARTICLE_STATE_FLYING = 1.0;
const float SAND_PARTICLE_STATE_SLIDING = 2.0;
const float SAND_PARTICLE_STATE_RESIDUE = 3.0;
const float SAND_PARTICLE_STATE_HELD = 4.0;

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

// ---- Owner layout of the control block -----------------------------------------------------
// bounds[0] = sun-space shadow map frame: xy = centre (sun basis u, v), z = extent (m), w = active
// bounds[1] = x = nearest sun depth, y = farthest sun depth of the particles, z = typical radius
// words[] (byte offset of words[k] = 160 + 4 k; the CPU mirrors these in particle_buffers.rs):
const uint SAND_WORD_SIMULATE_ARGS = 0u;       // uvec3 dispatch over [0, active)
const uint SAND_WORD_GATHER_ARGS = 4u;         // uvec3 dispatch over the survivors
// words 8..11 are free
const uint SAND_WORD_COARSE_DEPOSIT_ARGS = 12u;// uvec3 dispatch over the box of changed cells
const uint SAND_WORD_ACTIVE = 16u;             // particles processed this frame
const uint SAND_WORD_SURVIVORS = 17u;          // particles kept alive this frame
const uint SAND_WORD_RESIDUE = 18u;            // residue particles kept this frame
const uint SAND_WORD_RESIDUE_PREVIOUS = 19u;   // residue population of the previous frame
const uint SAND_WORD_APPLY_BOX = 20u;          // the box of changed cells the deposit apply pass of this frame works on
const uint SAND_WORD_COARSE_BOX = 24u;         // min x, min y, max x, max y (cells of the main grid changed, sand_deposit.glsl)
const uint SAND_WORD_SUN_BOUNDS = 28u;         // ordered floats: min u, max u, min v, max v, min d, max d
const uint SAND_WORD_EMITTED_VOLUME = 36u;     // statistics, fixed point 1e-9 m^3 (wraps)
const uint SAND_WORD_DEPOSITED_VOLUME = 37u;

// ---- Particle system buffers (bindings 106-109, owner: particle system) --------------------
#ifdef SAND_PARTICLES_WRITABLE
// Compaction target: survivors of the frame, copied back to slots [0, alive).
layout(std430, set=0, binding=106) buffer SandParticleScratch {
	SandParticle particle[];
} sandParticleScratch;
#endif

// Sun-space opacity map of the particles: optical depth plus nearest / farthest sun depth per
// texel. Lets the terrain, the particles themselves and anything else receive the shadow of the
// falling or sliding mass.
const int SAND_SHADOW_SIZE = 256;
const int SAND_SHADOW_TEXELS = SAND_SHADOW_SIZE * SAND_SHADOW_SIZE;
const float SAND_SHADOW_DEPTH_SCALE = 1048575.0; // 20 bit sun depth quantisation
const float SAND_SHADOW_DENSITY_SCALE = 256.0;   // optical depth fixed point

#ifdef SAND_PARTICLES_WRITABLE
layout(std430, set=0, binding=107) buffer SandParticleShadow {
#else
layout(std430, set=0, binding=107) readonly buffer SandParticleShadow {
#endif
	// [0, T) optical depth, [T, 2T) nearest quantised depth (max), [2T, 3T) farthest (min)
	uint texel[];
} sandParticleShadow;

// Per-particle lighting terms evaluated once per particle by sand_particle_light.comp and read
// by the impostor shaders: xy = octahedral surface normal (sliding / residue), z = sun
// visibility (terrain, rock, clumps, particle self shadow), w = ambient visibility, negative
// for a particle buried deep in the sliding layer (hidden under the ones above it, not drawn).
#ifdef SAND_PARTICLES_WRITABLE
layout(std430, set=0, binding=109) buffer SandParticleLight {
#else
layout(std430, set=0, binding=109) readonly buffer SandParticleLight {
#endif
	vec4 particle[];
} sandParticleLight;

vec2 sandOctahedralEncode(vec3 normal) {
	normal /= abs(normal.x) + abs(normal.y) + abs(normal.z);
	vec2 encoded = normal.xz;
	if (normal.y < 0.0) {
		encoded = (1.0 - abs(normal.zx)) * vec2(normal.x >= 0.0 ? 1.0 : -1.0, normal.z >= 0.0 ? 1.0 : -1.0);
	}

	return encoded;
}

vec3 sandOctahedralDecode(vec2 encoded) {
	vec3 normal = vec3(encoded.x, 1.0 - abs(encoded.x) - abs(encoded.y), encoded.y);
	if (normal.y < 0.0) {
		normal.xz = (1.0 - abs(normal.zx)) * vec2(normal.x >= 0.0 ? 1.0 : -1.0, normal.z >= 0.0 ? 1.0 : -1.0);
	}

	return normalize(normal);
}

// Orthonormal basis looking down the sun direction: x, y span the map, z points to the sun.
mat3 sandSunBasis(vec3 sunDir) {
	vec3 towardsSun = normalize(sunDir);
	vec3 helper = abs(towardsSun.y) > 0.98 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 1.0, 0.0);
	vec3 across = normalize(cross(helper, towardsSun));
	vec3 up = cross(towardsSun, across);

	return mat3(across, up, towardsSun);
}

// Visibility of the sun through one shadow texel for a receiver at quantised sun depth.
// `receiverDepth` already includes the bias that keeps neighbours in a sheet from shadowing
// each other.
float sandShadowTexelVisibility(ivec2 texel, float receiverDepth) {
	if (any(lessThan(texel, ivec2(0))) || any(greaterThanEqual(texel, ivec2(SAND_SHADOW_SIZE)))) {
		return 1.0;
	}

	int index = texel.y * SAND_SHADOW_SIZE + texel.x;
	uint density = sandParticleShadow.texel[index];
	if (density == 0u) {
		return 1.0;
	}

	float opticalDepth = float(density) / SAND_SHADOW_DENSITY_SCALE;
	float nearest = float(sandParticleShadow.texel[SAND_SHADOW_TEXELS + index]);
	float farthest = float(sandParticleShadow.texel[2 * SAND_SHADOW_TEXELS + index]);
	float thickness = max(nearest - farthest, 1.0);
	// Occluders are spread evenly between their nearest and farthest sun depth.
	float inFront = clamp((nearest - receiverDepth) / thickness, 0.0, 1.0);

	return exp(-opticalDepth * inFront);
}

// Sun visibility through airborne / sliding sand at a world position (1 = unshadowed).
float sandParticleSunVisibility(vec3 worldPos, vec3 sunDir) {
	vec4 frame = sandParticleControl.bounds[0];
	if (frame.w < 0.5) {
		return 1.0;
	}

	vec3 sunSpace = transpose(sandSunBasis(sunDir)) * worldPos;
	float texelSize = frame.z / float(SAND_SHADOW_SIZE);
	vec2 mapPosition = (sunSpace.xy - frame.xy) / texelSize + 0.5 * float(SAND_SHADOW_SIZE);
	if (any(lessThan(mapPosition, vec2(-4.0))) || any(greaterThan(mapPosition, vec2(float(SAND_SHADOW_SIZE) + 4.0)))) {
		return 1.0;
	}

	vec4 depthRange = sandParticleControl.bounds[1];
	if (sunSpace.z > depthRange.y + depthRange.z) {
		return 1.0;
	}

	// Occluders count only when they are more than a particle diameter closer to the sun.
	float biasedDepth = sunSpace.z + 2.0 * depthRange.z;
	float receiverDepth = clamp((biasedDepth - depthRange.x) / max(depthRange.y - depthRange.x, 1e-4), 0.0, 1.0) * SAND_SHADOW_DEPTH_SCALE;
	// Penumbra grows with the distance to the occluders (sun disc plus haze).
	float occluderDistance = max(depthRange.y - sunSpace.z, 0.0);
	float blurTexels = clamp((0.004 + 0.02 * occluderDistance) / texelSize, 0.5, 6.0);

	const vec2 TAPS[4] = vec2[4](vec2(-0.25, -0.75), vec2(0.75, -0.25), vec2(0.25, 0.75), vec2(-0.75, 0.25));
	float visibility = 0.0;
	for (int tapIndex = 0; tapIndex < 4; tapIndex++) {
		vec2 tap = mapPosition + TAPS[tapIndex] * blurTexels - 0.5;
		ivec2 base = ivec2(floor(tap));
		vec2 weight = tap - vec2(base);
		float bottom = mix(sandShadowTexelVisibility(base, receiverDepth), sandShadowTexelVisibility(base + ivec2(1, 0), receiverDepth), weight.x);
		float top = mix(sandShadowTexelVisibility(base + ivec2(0, 1), receiverDepth), sandShadowTexelVisibility(base + ivec2(1, 1), receiverDepth), weight.x);
		visibility += mix(bottom, top, weight.y);
	}

	return visibility * 0.25;
}

// Soil share of a grain (0 beach sand .. 1 soil of the grove) in steps of the tag, carried from where
// it was taken to where it lands (sandDepositVolume).
const float SAND_PARTICLE_SOIL_STEPS = 1023.0;

// tag.z of a particle: whether the emitter set the material anchor, and its soil share. A small
// integer, exact as a float.
float sandParticleTagZ(bool anchored, float soil) {
	uint share = uint(round(clamp(soil, 0.0, 1.0) * SAND_PARTICLE_SOIL_STEPS));
	return float((anchored ? 1u : 0u) | (share << 1u));
}

#ifdef SAND_PARTICLES_WRITABLE
// Reserves `count` consecutive ring-buffer slots and returns the first one. Slot i of the
// reservation is (first + i) % capacity. Any system may emit (clumps release into it, spills ...).
uint sandParticleAllocate(uint count) {
	return atomicAdd(sandParticleControl.emitHead, count) % sandParticleControl.capacity;
}

// Writes one new flying particle. `moisture` (0..1) decides cohesion and colour of the sand, `soil`
// (0..1) is its soil share.
void sandParticleEmit(uint index, vec3 position, float volume, vec3 velocity, float moisture, float soil) {
	SandParticle particle;
	particle.position = vec4(position, volume);
	particle.velocity = vec4(velocity, SAND_PARTICLE_STATE_FLYING);
	particle.extra = vec4(moisture, 0.0, 0.0, 0.0);
	particle.tag = vec4(0.0, 0.0, sandParticleTagZ(false, soil), 0.0);
	sandParticles.particle[index % sandParticleControl.capacity] = particle;
}

// Writes one grain of a held clump: state HELD, at rest, with the clump tag, the world XZ it was cut
// from as its material anchor and the soil share of the layer it was cut from.
void sandParticleEmitHeld(uint index, vec3 position, float volume, float moisture, float soil, vec2 anchorXZ, uint clumpSlot, uint grainIndex, uint clumpSerial) {
	SandParticle particle;
	particle.position = vec4(position, volume);
	particle.velocity = vec4(0.0, 0.0, 0.0, SAND_PARTICLE_STATE_HELD);
	particle.extra = vec4(moisture, 0.0, anchorXZ);
	particle.tag = vec4(float(clumpSlot + 1u), float(grainIndex), sandParticleTagZ(true, soil), float(clumpSerial));
	sandParticles.particle[index % sandParticleControl.capacity] = particle;
}
#endif

bool sandParticleHasAnchor(SandParticle particle) {
	return (uint(particle.tag.z + 0.5) & 1u) != 0u;
}

// Soil share of the sand of the particle, 0..1.
float sandParticleSoil(SandParticle particle) {
	return float(uint(particle.tag.z + 0.5) >> 1u) / SAND_PARTICLE_SOIL_STEPS;
}

// Clump slot owning the particle, or -1.
int sandParticleClumpSlot(SandParticle particle) {
	return int(particle.tag.x + 0.5) - 1;
}

uint sandParticleGrainIndex(SandParticle particle) {
	return uint(particle.tag.y + 0.5);
}

uint sandParticleClumpSerial(SandParticle particle) {
	return uint(particle.tag.w + 0.5);
}

#endif
