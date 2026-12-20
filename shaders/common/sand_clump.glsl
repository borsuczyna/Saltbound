// Held sand: a round piece of ground cut out of the detail window that turns into a cloud of fine
// grains held together by attraction towards the hold point. Grains that are close together merge
// into ONE smooth sand surface (like metaballs / a liquid): every frame they are splatted into a
// small density grid that follows the cloud and the iso-surface of that grid is ray-marched and
// shaded with the terrain sand material. Single grains are never drawn on their own.
// OWNER: clump system (src/sim/sand/clump.rs, shaders/sim/sand_clump*.comp,
// shaders/terrain/sand_clump_*, src/renderer/clump_draw.rs).
//
// Life of a clump (slot SAND_CLUMP_GRAIN_SLOT carries the grains):
//   cut      sand_clump_cut.comp copies the ground surface of the round footprint into layer
//            `emission.z` of iClumpSurface and lowers the detail heights by the cut thickness
//            (flat bottom parallel to the local ground, vertical walls). The removed volume is
//            stored in velocity.w and is returned exactly on release.
//   grains   sand_clump_grains.comp fills the cut volume with `cloud.w` grains (INIT), then every
//            frame pulls each grain towards its home position around the cloud centre (HOLD).
//   carried  sand_clump_carry.comp moves the cloud centre towards the reticle (critically
//            damped spring) and evaluates the heightfield sun visibility at the centre.
//   surface  sand_clump_field.comp CLEAR / SPLAT / RESOLVE builds the density grid (grains per
//            voxel) around the cloud for the merged surface.
//   released sand_clump_release.comp hands every grain to the particle system
//            (sand_particles.glsl) with its position, velocity and volume / count.
//
// "Cut frame": the world at the moment of the cut rotated by the cut yaw about +Y; cut-frame
// (x, z) maps to the world xz it was cut from by sandClumpCutToWorld().
//
// iClumpSurface texel (128 x 128 per layer, covering cut-frame x, z in [-extent, extent]):
//   r = ground height above the cut bottom (m), g = moisture, b = disturbance, a = ripple amplitude
#ifndef SAND_CLUMP_GLSL
#define SAND_CLUMP_GLSL

#include "bindings.glsl"

const int SAND_CLUMP_CAPACITY = 4;
// Texels per side of each layer of iClumpSurface / uClumpSurface.
const int SAND_CLUMP_SURFACE_SIZE = 128;
// Only this slot has grains (the player holds one clump at a time).
const int SAND_CLUMP_GRAIN_SLOT = 0;
// Grain buffer size; must match CLUMP_GRAIN_CAPACITY in src/sim/sand/resources.rs.
const int SAND_CLUMP_GRAIN_CAPACITY = 49152;

const float SAND_CLUMP_STATE_FREE = 0.0;
const float SAND_CLUMP_STATE_HELD = 1.0;
const float SAND_CLUMP_STATE_RELEASED = 2.0;

const float SAND_CLUMP_KIND_DISC = 0.0;
const float SAND_CLUMP_KIND_BOX = 1.0;

// Density grid of the held cloud: SAND_CLUMP_FIELD_SIZE^3 voxels centred on the cloud.
const int SAND_CLUMP_FIELD_SIZE = 64;
const int SAND_CLUMP_FIELD_VOXELS = SAND_CLUMP_FIELD_SIZE * SAND_CLUMP_FIELD_SIZE * SAND_CLUMP_FIELD_SIZE;
// Grains per voxel on the merged sand surface.
const float SAND_CLUMP_FIELD_ISO = 1.1;
// Fixed-point scale of the splat accumulation.
const float SAND_CLUMP_FIELD_SCALE = 4096.0;

// Vertical squash of the cloud (it hangs slightly flattened).
const float SAND_CLUMP_CLOUD_SQUASH = 0.8;

struct SandClump {
	vec4 position;  // xyz world centre of the held sand cloud, w = state (0 free, 1 held, 2 released)
	vec4 cloud;     // x = core radius (m), y = heightfield sun visibility at the centre, z = lump seed, w = grain count
	vec4 shape;     // cut footprint: x = half extent x (radius), y = half extent z, z = thickness, w = kind
	vec4 velocity;  // xyz centre velocity (m/s), w = sand volume removed by the cut (m^3)
	vec4 extra;     // xy = world xz of the cut centre, z = cut yaw (rad), w = surface half extent (m)
	vec4 material;  // x = moisture at the cut, y = time held (s), zw = cut bottom plane slope dh/dx, dh/dz
	vec4 ground;    // x = ground plane height at the cut centre, yzw reserved
	vec4 grid;      // xyz = world position of the density grid's minimum corner, w = voxel size (m)
	uvec4 emission; // x = first particle slot, y = particle count, z = surface layer, w = reserved
};

// One held grain. Grain i of the held cloud; its seed is sandClumpGrainSeed(i).
struct SandClumpGrain {
	vec4 position;  // xyz world (m), w = reserved
	vec4 velocity;  // xyz (m/s), w = moisture (0..1)
};

#ifdef SAND_CLUMP_WRITABLE
layout(std430, set=0, binding=99) buffer SandClumps {
#else
layout(std430, set=0, binding=99) readonly buffer SandClumps {
#endif
	ivec4 control;    // x = number of successful cuts, yzw reserved
	SandClump clump[SAND_CLUMP_CAPACITY];
	uint words[256];
} sandClumps;

#ifdef SAND_CLUMP_WRITABLE
layout(std430, set=0, binding=104) buffer SandClumpGrains {
#else
layout(std430, set=0, binding=104) readonly buffer SandClumpGrains {
#endif
	uint accumulation[SAND_CLUMP_FIELD_VOXELS]; // splat target (fixed point), cleared every frame
	float density[SAND_CLUMP_FIELD_VOXELS];     // smoothed grains per voxel, x fastest
	SandClumpGrain grain[];
} sandClumpGrains;

bool sandClumpHeld(SandClump clump) {
	return abs(clump.position.w - SAND_CLUMP_STATE_HELD) < 0.5;
}

// ---- Per-grain random numbers ------------------------------------------------------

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

int sandClumpVoxelIndex(ivec3 voxel) {
	return (voxel.z * SAND_CLUMP_FIELD_SIZE + voxel.y) * SAND_CLUMP_FIELD_SIZE + voxel.x;
}

// Continuous voxel coordinate of a world position (voxel centres at integer + 0.5).
vec3 sandClumpGridCoordinate(SandClump clump, vec3 worldPos) {
	return (worldPos - clump.grid.xyz) / clump.grid.w;
}

float sandClumpVoxelDensity(ivec3 voxel) {
	if (any(lessThan(voxel, ivec3(0))) || any(greaterThanEqual(voxel, ivec3(SAND_CLUMP_FIELD_SIZE)))) {
		return 0.0;
	}

	return sandClumpGrains.density[sandClumpVoxelIndex(voxel)];
}

// Trilinear grains-per-voxel density at a voxel coordinate (0 outside the grid).
float sandClumpDensityAtCoordinate(vec3 coordinate) {
	vec3 position = coordinate - 0.5;
	ivec3 base = ivec3(floor(position));
	vec3 blend = position - vec3(base);

	float x00 = mix(sandClumpVoxelDensity(base), sandClumpVoxelDensity(base + ivec3(1, 0, 0)), blend.x);
	float x10 = mix(sandClumpVoxelDensity(base + ivec3(0, 1, 0)), sandClumpVoxelDensity(base + ivec3(1, 1, 0)), blend.x);
	float x01 = mix(sandClumpVoxelDensity(base + ivec3(0, 0, 1)), sandClumpVoxelDensity(base + ivec3(1, 0, 1)), blend.x);
	float x11 = mix(sandClumpVoxelDensity(base + ivec3(0, 1, 1)), sandClumpVoxelDensity(base + ivec3(1, 1, 1)), blend.x);

	return mix(mix(x00, x10, blend.y), mix(x01, x11, blend.y), blend.z);
}

float sandClumpDensityAt(SandClump clump, vec3 worldPos) {
	return sandClumpDensityAtCoordinate(sandClumpGridCoordinate(clump, worldPos));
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

// ---- Cloud occlusion ---------------------------------------------------------------

// Cloud-space offset (squash removed) of a world position.
vec3 sandClumpCloudOffset(SandClump clump, vec3 worldPos) {
	vec3 offset = worldPos - clump.position.xyz;
	offset.y /= SAND_CLUMP_CLOUD_SQUASH;

	return offset;
}

// Optical depth (in core radii) of the cloud core along a ray: the core is a sphere of radius
// cloud.x in squashed space with a density falling off towards its rim.
float sandClumpOpticalDepth(SandClump clump, vec3 worldPos, vec3 direction) {
	float radius = clump.cloud.x;
	vec3 origin = sandClumpCloudOffset(clump, worldPos) / radius;
	vec3 ray = direction;
	ray.y /= SAND_CLUMP_CLOUD_SQUASH;
	float rayLength = length(ray);
	ray /= rayLength;

	float along = -dot(origin, ray);
	if (along <= 0.0 && dot(origin, origin) > 1.0) {
		return 0.0;
	}
	float closest2 = dot(origin, origin) - along * along;
	float halfChord2 = 1.0 - closest2;
	if (halfChord2 <= 0.0) {
		return 0.0;
	}
	float halfChord = sqrt(halfChord2);
	float enter = max(along - halfChord, 0.0);
	float leave = along + halfChord;

	// Density 1 - r^2 integrated along the chord: denser middle, soft limb.
	float chord = max(leave - enter, 0.0);
	return chord * (1.0 - closest2) * 0.75;
}

// ---- Shadows -----------------------------------------------------------------------

const float SAND_CLUMP_SHADOW_DENSITY = 4.5;   // optical depth per core radius
const float SAND_CLUMP_SHADOW_SOFTNESS = 0.02; // penumbra growth per metre to the occluder

// Sun visibility through one held cloud (1 = unshadowed): Beer-Lambert through the core with
// a penumbra that widens with the distance to the cloud.
float sandClumpSunVisibilityOf(SandClump clump, vec3 worldPos, vec3 sunDir) {
	float radius = clump.cloud.x;
	if (radius <= 0.0) {
		return 1.0;
	}

	vec3 toCentre = clump.position.xyz - worldPos;
	float distance = max(dot(toCentre, sunDir), 0.0);
	float blur = 1.0 + SAND_CLUMP_SHADOW_SOFTNESS * distance / radius;
	float depth = sandClumpOpticalDepth(clump, worldPos, sunDir) / blur;

	return exp(-SAND_CLUMP_SHADOW_DENSITY * depth);
}

// Sun visibility through every held cloud except `skipSlot` (-1 = none).
float sandClumpSunVisibilityExcept(vec3 worldPos, vec3 sunDir, int skipSlot) {
	float visibility = 1.0;
	for (int slot = 0; slot < SAND_CLUMP_CAPACITY; slot++) {
		SandClump clump = sandClumps.clump[slot];
		if (slot == skipSlot || !sandClumpHeld(clump)) {
			continue;
		}
		visibility *= sandClumpSunVisibilityOf(clump, worldPos, sunDir);
	}

	return visibility;
}

// Sun visibility through held clumps at a world position (1 = unshadowed).
float sandClumpSunVisibility(vec3 worldPos, vec3 sunDir) {
	return sandClumpSunVisibilityExcept(worldPos, sunDir, -1);
}

// ---- Secondary rays -------------------------------------------------------------

// Ellipsoid standing in for a held cloud in the path tracer.
vec3 sandClumpProxyCentre(SandClump clump) {
	return clump.position.xyz;
}

vec3 sandClumpProxyRadii(SandClump clump) {
	return clump.cloud.x * vec3(0.85, 0.85 * SAND_CLUMP_CLOUD_SQUASH, 0.85);
}

#endif
