// Held sand: a round piece of ground cut out of the beach whose grains ARE particles of
// the shared particle system (sand_particles.glsl). The grains are emitted once, at the cut, in
// state HELD and tagged with the clump (SandParticle.tag). While held, sand_clump_grains.comp
// pulls them towards their home positions in a lumpy ball around the hold point; releasing only
// flips them to FLYING, and the particle system owns them from then on.
//
// Look: grains close together merge into ONE sand surface (like metaballs / a liquid). Every frame
// the tagged grains are splatted into a density grid fitted around them, whose iso-surface is
// ray-marched and shaded with the loose sand material. The grid keeps following the released
// grains (state TRACKING) while they fall, squash and spread, until none of them is left in
// flight or sliding. Tagged grains inside the merged mass are not drawn as impostors (the field
// pass flags them in the particle light buffer), so only grains that break away from the mass
// show as single particles, and nothing changes visually at the moment of release.
// OWNER: clump system (src/sim/sand/clump.rs, shaders/sim/sand_clump*.comp,
// shaders/terrain/sand_clump_*, src/renderer/clump_draw.rs).
//
// Life of a clump in slot s (slots 0 .. SAND_CLUMP_FIELD_SLOTS - 1 have a density grid):
//   cut       sand_clump_cut.comp copies the ground surface of the round footprint into layer
//             `emission.z` of iClumpSurface, lowers the sand by the cut thickness through the change
//             images (sand_deposit.glsl; flat bottom parallel to the local ground, walls that run
//             out smoothly, cut texel for texel in the fine relief), stores the exact removed
//             volume in velocity.w and reserves one particle slot per grain.
//   emitted   sand_clump_grains.comp EMIT fills the cut volume with the grains (HELD particles,
//             volume = cut volume / count each, material anchor = the world XZ they came from).
//   held      sand_clump_carry.comp HOLD moves the ball centre towards the reticle (critically
//             damped spring); sand_clump_grains.comp HOLD springs every grain to its home. A dry
//             handful runs out between the fingers meanwhile (SAND_HAND_OUTFLOW).
//   released  sand_clump_carry.comp RELEASE (state TRACKING), sand_clump_grains.comp RELEASE
//             (HELD -> FLYING): the handful fans out as it leaves the hand (sandHandFan). No copy,
//             no new particles.
//   tracking  sand_clump_field.comp builds the grid every frame; sand_clump_carry.comp FIT refits
//             it to the tagged grains and frees the slot when none is flying or sliding any more.
//
// "Cut frame": the world at the moment of the cut rotated by the cut yaw about +Y; cut-frame
// (x, z) maps to the world xz it was cut from by sandClumpCutToWorld().
//
// iClumpSurface texel (128 x 128 per layer, covering cut-frame x, z in [-extent, extent]):
//   r = ground height above the cut bottom (m), g = moisture, b = disturbance, a = ripple amplitude
#ifndef SAND_CLUMP_GLSL
#define SAND_CLUMP_GLSL

#include "bindings.glsl"
#include "sand_particles.glsl"

const int SAND_CLUMP_CAPACITY = 4;
// Texels per side of each layer of iClumpSurface / uClumpSurface.
const int SAND_CLUMP_SURFACE_SIZE = 128;
// Slots with a density grid (the player's clumps alternate between them, so a new grab does not
// take the grid away from sand that is still landing). Must match CLUMP_FIELD_SLOTS in
// src/sim/sand/resources.rs.
const int SAND_CLUMP_FIELD_SLOTS = 2;
// Most grains one clump is cut into; must match CLUMP_MAX_GRAINS in src/sim/sand/resources.rs.
const int SAND_CLUMP_MAX_GRAINS = 49152;

const float SAND_CLUMP_STATE_FREE = 0.0;
const float SAND_CLUMP_STATE_HELD = 1.0;
const float SAND_CLUMP_STATE_TRACKING = 2.0;

const float SAND_CLUMP_KIND_DISC = 0.0;
const float SAND_CLUMP_KIND_BOX = 1.0;

// Density grid: SAND_CLUMP_FIELD_SIZE^3 voxels per field slot, fitted around the clump's grains.
const int SAND_CLUMP_FIELD_SIZE = 64;
const int SAND_CLUMP_FIELD_VOXELS = SAND_CLUMP_FIELD_SIZE * SAND_CLUMP_FIELD_SIZE * SAND_CLUMP_FIELD_SIZE;
// The field is the solid volume fraction of sand (independent of the voxel size). The merged
// surface lies at this fraction: just outside the outermost grains of a packed mass, so every
// grain of the held ball is inside it.
const float SAND_CLUMP_FIELD_ISO = 0.18;
// Fixed-point scale of the splatted volume fraction.
const float SAND_CLUMP_FIELD_SCALE = 65536.0;
// Fixed-point unit (m) of the splatted material anchor offsets.
const float SAND_CLUMP_ANCHOR_UNIT = 0.0005;
// The material anchor varies slowly: it lives on a grid of half the resolution (2^3 density
// voxels per anchor voxel), splatted trilinearly.
const int SAND_CLUMP_ANCHOR_SIZE = SAND_CLUMP_FIELD_SIZE / 2;
const int SAND_CLUMP_ANCHOR_VOXELS = SAND_CLUMP_ANCHOR_SIZE * SAND_CLUMP_ANCHOR_SIZE * SAND_CLUMP_ANCHOR_SIZE;

// Vertical squash of the held ball (it hangs slightly flattened).
const float SAND_CLUMP_CLOUD_SQUASH = 0.8;
// Solid fraction of the held ball (loose, airy sand).
const float SAND_CLUMP_PACKING = 0.7;

struct SandClump {
	vec4 position;  // xyz world centre of the ball (held) or of the grains (tracking), w = state
	vec4 cloud;     // x = ball radius (m), y = share of the radius over which the cut wall runs out, z = lump seed, w = grain count
	vec4 shape;     // cut footprint: x = half extent x (radius), y = half extent z, z = thickness, w = kind
	vec4 velocity;  // xyz centre velocity (m/s), w = sand volume removed by the cut (m^3)
	vec4 extra;     // xy = world xz of the cut centre, z = cut yaw (rad), w = surface half extent (m)
	vec4 material;  // x = moisture at the cut, y = time since the cut (s), zw = cut bottom plane slope
	vec4 ground;    // x = ground plane height at the cut centre, y = cut serial, z = minimum voxel size (m)
	vec4 grid;      // xyz = world position of the density grid's minimum corner, w = voxel size (m)
	uvec4 emission; // x = first particle slot, y = particle count, z = surface layer, w = grains tracked last frame
};

#ifdef SAND_CLUMP_WRITABLE
layout(std430, set=0, binding=99) buffer SandClumps {
#else
layout(std430, set=0, binding=99) readonly buffer SandClumps {
#endif
	ivec4 control;    // x = number of successful cuts, y = cut volume total (fixed point 1e-9 m^3, wraps)
	SandClump clump[SAND_CLUMP_CAPACITY];
	uint words[256];  // per field slot, SAND_CLUMP_WORDS_PER_SLOT words (see below)
} sandClumps;

// Per-frame statistics of a slot's grains, accumulated by sand_clump_field.comp BOUNDS:
const uint SAND_CLUMP_WORDS_PER_SLOT = 16u;
const uint SAND_CLUMP_WORD_TRACKED = 0u;  // grains of the clump that are flying, sliding or held
const uint SAND_CLUMP_WORD_SUM = 1u;      // 3 words, int sum of offsets from position.xyz (SAND_CLUMP_SUM_UNIT)
const uint SAND_CLUMP_WORD_MIN = 4u;      // 3 words, ordered float bits of the minimum corner
const uint SAND_CLUMP_WORD_MAX = 7u;      // 3 words, ordered float bits of the maximum corner
const float SAND_CLUMP_SUM_UNIT = 0.001;  // m

uint sandClumpWord(int slot, uint word) {
	return uint(slot) * SAND_CLUMP_WORDS_PER_SLOT + word;
}

// Float bits whose unsigned order matches the float order (for atomicMin / atomicMax).
uint sandClumpOrderedFromFloat(float value) {
	uint bits = floatBitsToUint(value);

	return (bits & 0x80000000u) != 0u ? ~bits : (bits | 0x80000000u);
}

float sandClumpFloatFromOrdered(uint ordered) {
	uint bits = (ordered & 0x80000000u) != 0u ? (ordered & 0x7FFFFFFFu) : ~ordered;

	return uintBitsToFloat(bits);
}

// Density grid of the field slots (binding 104), per slot: the splatted volume fraction (cleared
// and splatted every frame), the smoothed fraction the renderer samples, and the half-resolution
// material anchor (weight and weighted anchor offset from the cut centre, read directly).
#ifdef SAND_CLUMP_WRITABLE
layout(std430, set=0, binding=104) buffer SandClumpField {
#else
layout(std430, set=0, binding=104) readonly buffer SandClumpField {
#endif
	uint fraction[SAND_CLUMP_FIELD_SLOTS * SAND_CLUMP_FIELD_VOXELS];       // splatted volume fraction (fixed point)
	float density[SAND_CLUMP_FIELD_SLOTS * SAND_CLUMP_FIELD_VOXELS];       // smoothed volume fraction
	uint anchorWeight[SAND_CLUMP_FIELD_SLOTS * SAND_CLUMP_ANCHOR_VOXELS];  // splatted fraction (fixed point)
	int anchorX[SAND_CLUMP_FIELD_SLOTS * SAND_CLUMP_ANCHOR_VOXELS];        // weight x anchor offset (SAND_CLUMP_ANCHOR_UNIT)
	int anchorZ[SAND_CLUMP_FIELD_SLOTS * SAND_CLUMP_ANCHOR_VOXELS];
} sandClumpField;

bool sandClumpHeld(SandClump clump) {
	return abs(clump.position.w - SAND_CLUMP_STATE_HELD) < 0.5;
}

bool sandClumpTracking(SandClump clump) {
	return abs(clump.position.w - SAND_CLUMP_STATE_TRACKING) < 0.5;
}

// The clump has grains that are drawn through its density grid.
bool sandClumpHasField(SandClump clump) {
	return (sandClumpHeld(clump) || sandClumpTracking(clump)) && clump.grid.w > 0.0;
}

uint sandClumpSerial(SandClump clump) {
	return uint(clump.ground.y + 0.5);
}

// The particle is a grain of the clump in `slot` (and of its current cut, not an older one).
bool sandClumpOwnsParticle(SandClump clump, int slot, SandParticle particle) {
	return sandParticleClumpSlot(particle) == slot && sandParticleClumpSerial(particle) == sandClumpSerial(clump);
}

// ---- Per-grain random numbers ------------------------------------------------------

// R3 low-discrepancy sequence (plastic number powers in 0.32 fixed point): grain i fills the
// cut volume evenly and keeps the same sample for its home position in the ball.
const uvec3 SAND_CLUMP_SEQUENCE_STEP = uvec3(3518319154u, 2882110346u, 2360945575u);

vec3 sandClumpGrainSample(uint grainIndex) {
	uvec3 value = SAND_CLUMP_SEQUENCE_STEP * grainIndex + uvec3(2147483648u);

	return vec3(value >> 8u) * (1.0 / 16777216.0);
}

uvec4 sandClumpHash(uint value) {
	uvec4 state = uvec4(value) * uvec4(1664525u, 22695477u, 134775813u, 214013u) + uvec4(1013904223u, 1u, 7u, 2531011u);
	state ^= state >> 16u;
	state *= 2246822519u;
	state ^= state >> 13u;
	state *= 3266489917u;
	state ^= state >> 16u;

	return state;
}

// Four uniform numbers in [0, 1) for grain `index`.
vec4 sandClumpGrainSeed(uint index) {
	return vec4(sandClumpHash(index) >> 8u) * (1.0 / 16777216.0);
}

// ---- Density grid ------------------------------------------------------------------

int sandClumpVoxelIndex(int slot, ivec3 voxel) {
	return slot * SAND_CLUMP_FIELD_VOXELS + (voxel.z * SAND_CLUMP_FIELD_SIZE + voxel.y) * SAND_CLUMP_FIELD_SIZE + voxel.x;
}

bool sandClumpInsideGrid(ivec3 voxel) {
	return all(greaterThanEqual(voxel, ivec3(0))) && all(lessThan(voxel, ivec3(SAND_CLUMP_FIELD_SIZE)));
}

// Continuous voxel coordinate of a world position (voxel centres at integer + 0.5).
vec3 sandClumpGridCoordinate(SandClump clump, vec3 worldPos) {
	return (worldPos - clump.grid.xyz) / clump.grid.w;
}

float sandClumpVoxelDensity(int slot, ivec3 voxel) {
	return sandClumpInsideGrid(voxel) ? sandClumpField.density[sandClumpVoxelIndex(slot, voxel)] : 0.0;
}

int sandClumpAnchorIndex(int slot, ivec3 voxel) {
	return slot * SAND_CLUMP_ANCHOR_VOXELS + (voxel.z * SAND_CLUMP_ANCHOR_SIZE + voxel.y) * SAND_CLUMP_ANCHOR_SIZE + voxel.x;
}

bool sandClumpInsideAnchorGrid(ivec3 voxel) {
	return all(greaterThanEqual(voxel, ivec3(0))) && all(lessThan(voxel, ivec3(SAND_CLUMP_ANCHOR_SIZE)));
}

// Anchor voxel: xy = weighted anchor offset (fixed point), z = weight.
vec3 sandClumpAnchorVoxel(int slot, ivec3 voxel) {
	if (!sandClumpInsideAnchorGrid(voxel)) {
		return vec3(0.0);
	}

	int index = sandClumpAnchorIndex(slot, voxel);
	return vec3(float(sandClumpField.anchorX[index]), float(sandClumpField.anchorZ[index]), float(sandClumpField.anchorWeight[index]));
}

// Trilinear volume fraction at a voxel coordinate (0 outside the grid).
float sandClumpDensityAtCoordinate(int slot, vec3 coordinate) {
	vec3 position = coordinate - 0.5;
	ivec3 base = ivec3(floor(position));
	vec3 blend = position - vec3(base);

	float x00 = mix(sandClumpVoxelDensity(slot, base), sandClumpVoxelDensity(slot, base + ivec3(1, 0, 0)), blend.x);
	float x10 = mix(sandClumpVoxelDensity(slot, base + ivec3(0, 1, 0)), sandClumpVoxelDensity(slot, base + ivec3(1, 1, 0)), blend.x);
	float x01 = mix(sandClumpVoxelDensity(slot, base + ivec3(0, 0, 1)), sandClumpVoxelDensity(slot, base + ivec3(1, 0, 1)), blend.x);
	float x11 = mix(sandClumpVoxelDensity(slot, base + ivec3(0, 1, 1)), sandClumpVoxelDensity(slot, base + ivec3(1, 1, 1)), blend.x);

	return mix(mix(x00, x10, blend.y), mix(x01, x11, blend.y), blend.z);
}

float sandClumpDensityAt(SandClump clump, int slot, vec3 worldPos) {
	return sandClumpDensityAtCoordinate(slot, sandClumpGridCoordinate(clump, worldPos));
}

// Continuous anchor-grid coordinate of a density voxel coordinate.
vec3 sandClumpAnchorCoordinate(vec3 coordinate) {
	return coordinate * (float(SAND_CLUMP_ANCHOR_SIZE) / float(SAND_CLUMP_FIELD_SIZE));
}

// Material anchor (world XZ the sand there was cut from) at a density voxel coordinate: the
// trilinear weighted anchor divided by the trilinear weight.
vec2 sandClumpAnchorAtCoordinate(SandClump clump, int slot, vec3 coordinate) {
	vec3 position = sandClumpAnchorCoordinate(coordinate) - 0.5;
	ivec3 base = ivec3(floor(position));
	vec3 blend = position - vec3(base);

	vec3 x00 = mix(sandClumpAnchorVoxel(slot, base), sandClumpAnchorVoxel(slot, base + ivec3(1, 0, 0)), blend.x);
	vec3 x10 = mix(sandClumpAnchorVoxel(slot, base + ivec3(0, 1, 0)), sandClumpAnchorVoxel(slot, base + ivec3(1, 1, 0)), blend.x);
	vec3 x01 = mix(sandClumpAnchorVoxel(slot, base + ivec3(0, 0, 1)), sandClumpAnchorVoxel(slot, base + ivec3(1, 0, 1)), blend.x);
	vec3 x11 = mix(sandClumpAnchorVoxel(slot, base + ivec3(0, 1, 1)), sandClumpAnchorVoxel(slot, base + ivec3(1, 1, 1)), blend.x);
	vec3 weighted = mix(mix(x00, x10, blend.y), mix(x01, x11, blend.y), blend.z);

	return clump.extra.xy + weighted.xy / max(weighted.z, 1.0) * SAND_CLUMP_ANCHOR_UNIT;
}

// ---- Cut frame ---------------------------------------------------------------------

vec2 sandClumpRotate2(vec2 vector, float angle) {
	float cosine = cos(angle);
	float sine = sin(angle);

	return vec2(vector.x * cosine + vector.y * sine, -vector.x * sine + vector.y * cosine);
}

// World xz a cut-frame point (x, z) was cut from.
vec2 sandClumpCutToWorld(vec2 local, vec4 extra) {
	return extra.xy + sandClumpRotate2(local, extra.z);
}

vec2 sandClumpWorldToCut(vec2 worldXZ, vec4 extra) {
	return sandClumpRotate2(worldXZ - extra.xy, -extra.z);
}

// Texture coordinate of a cut-frame point (x, z) in its iClumpSurface layer.
vec2 sandClumpSurfaceUv(vec2 local, float extent) {
	return local / (2.0 * extent) + 0.5;
}

// ---- Footprint shape -------------------------------------------------------------

float sandClumpExponent(vec4 shape) {
	return shape.w < 0.5 ? 2.0 : 8.0;
}

// Approximate signed distance (m) from the footprint outline, negative inside.
float sandClumpShapeDistance(vec2 local, vec4 shape) {
	float exponent = sandClumpExponent(shape);
	vec2 scaled = abs(local) / shape.xy;
	float radius = pow(pow(scaled.x, exponent) + pow(scaled.y, exponent), 1.0 / exponent);

	return (radius - 1.0) * min(shape.x, shape.y);
}

// Share of the full depth of a cut at a point `inside` metres within its outline: the wall runs
// out smoothly (no slope at the rim nor at the foot) over `bevel` of the radius, the bottom is flat.
float sandClumpCutDepthShare(float inside, float radius, float bevel) {
	float t = clamp(inside / max(bevel * radius, 1e-5), 0.0, 1.0);

	return t * t * (3.0 - 2.0 * t);
}

// Volume of such a cut over that of the cylinder pi r^2 h: 1 - b + 0.3 b^2 for a wall share b (a
// bowl, b = 1, holds 0.3 of the cylinder).
float sandClumpCutVolumeShare(float bevel) {
	return 1.0 - bevel + 0.3 * bevel * bevel;
}

// Uniform point in the footprint from two uniform numbers: polar mapping scaled by the outline
// radius per direction (exact for the disc).
vec2 sandClumpFootprintPoint(vec2 unitSample, vec4 shape) {
	float angle = 6.2831853 * unitSample.y;
	vec2 direction = vec2(cos(angle), sin(angle));
	float exponent = sandClumpExponent(shape);
	vec2 magnitude = abs(direction);
	float outlineRadius = pow(pow(magnitude.x, exponent) + pow(magnitude.y, exponent), -1.0 / exponent);

	return direction * sqrt(unitSample.x) * outlineRadius * shape.xy;
}

// ---- Secondary rays -------------------------------------------------------------

// Ellipsoid standing in for a held ball in the path tracer.
vec3 sandClumpProxyCentre(SandClump clump) {
	return clump.position.xyz;
}

vec3 sandClumpProxyRadii(SandClump clump) {
	return clump.cloud.x * vec3(0.85, 0.85 * SAND_CLUMP_CLOUD_SQUASH, 0.85);
}

// ---- Laws of sand in hand ------------------------------------------------------------
// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/law.ts (ballHold, HANDFUL, beverloo), src/physics/SandFlight.ts (launch)

// Damp sand from this moisture on holds together as a ball; drier sand is a handful that runs.
const float SAND_BALL_MOISTURE = 0.08;
// The largest ball a pair of hands makes, m of radius.
const float SAND_BALL_LARGEST = 0.12;
// The most two cupped hands scoop of dry sand, m3. Swash lets one hand close on 0.3 l; the player
// scoops with both hands and a full scoop leaves a hole as wide as a damp one (sand_clump_plan.glsl),
// which then runs out between the fingers (SAND_HAND_OUTFLOW).
const float SAND_DRY_SCOOP = 2.5e-3;
// Dry sand running out of a closed hand, m3/s: Beverloo's law for the 16 mm gap between the fingers
// (Mankoc et al. 2007), C rho_b sqrt(g) (D - k d)^2.5 with C 0.58, k 2.9 and grains of 0.3 mm,
// 77 g/s at a bulk density of 1500 kg/m3.
const float SAND_HAND_OUTFLOW = 5.12e-5;

// How well damp sand holds together, 0..1: it bonds from 3 to 20 % moisture and turns to slurry when
// saturated.
float sandHandHold(float moisture) {
	return smoothstep(0.03, 0.2, moisture) * (1.0 - 0.45 * smoothstep(0.85, 1.0, moisture));
}

// Velocity of a grain of a handful that leaves the hand at `velocity`: thrown fast it spreads sideways
// into a fan and along its way into a stream (dry +-0.5 rad and 45 % slower at most, damp +-0.25 rad
// and 25 %); let fall it runs out of the opening hand around. `seed`, `more`: uniform numbers of the
// grain.
vec3 sandHandFan(vec3 velocity, float moisture, vec4 seed, vec4 more) {
	float hold = sandHandHold(moisture);
	float speed = length(velocity);
	float thrown = smoothstep(0.6, 3.0, speed);
	float fan = mix(0.5, 0.25, hold) * thrown;
	float slower = mix(0.45, 0.25, hold) * thrown;
	float around = mix(0.32, 0.1, hold) * (1.0 - thrown) + 0.04;
	float turn = (2.0 * seed.x - 1.0) * fan;
	float k = 1.0 - slower * seed.y;
	float gauss = sqrt(-2.0 * log(max(seed.z, 1e-6))) * cos(6.2831853 * seed.w);
	float lift = gauss * mix(0.1, 0.06, hold) * thrown * speed;
	vec2 level = vec2(velocity.x * cos(turn) - velocity.z * sin(turn), velocity.x * sin(turn) + velocity.z * cos(turn));
	float push = sqrt(more.x) * around;
	float way = 6.2831853 * more.y;
	return vec3(level.x * k + cos(way) * push, velocity.y * k + lift, level.y * k + sin(way) * push);
}

#endif
