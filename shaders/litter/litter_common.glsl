// Litter on the ground: the scatter rule shared by the cull, the pick, the contact shading of the
// terrain and the far colour patches. Every item is a pure function of its cell on one of three grids
// (LITTER_CELL_0..2), of the ground map, of the wash map and of the density setting, so nothing is
// stored per item: an item taken into the hands is remembered by its key (uGround.taken).
//
// Each kind owns a fixed slice of the cell's random number; how much of the slice is used grows with
// its amount on the ground. Litter that water washes away or piles up in the wrack line appears and
// disappears without any other item changing its kind.
#ifndef LITTER_COMMON_GLSL
#define LITTER_COMMON_GLSL

#include "ground_map.glsl"
#include "litter_kinds.glsl"

// x: share of the litter the water has washed away (0..1), y: wrack piled up at the swash limit (0..1).
layout(set=0, binding=194) uniform sampler2D uLitterWash;
layout(set=0, binding=195, rg16f) uniform image2D iLitterWash;

#define LITTER_MAX_PER_MESH 1024u
#define LITTER_DRIFT_SCALE 10000.0
// vec4 per drawn item: (position, scale), rotation, (kind, variant, wetness, mode), drape.
#define LITTER_INSTANCE_VEC4 4u
// Pieces whose ground was dug away, reported per frame at most (litter_support.glsl).
#define LITTER_FALL_SLOTS 8u
// Branches near the player that are not bodies yet, reported per frame at most (litter_wake.comp),
// and how near (m); mirrors src/world/ground_cover/branch_field.rs.
#define LITTER_WAKE_SLOTS 24u
#define LITTER_WAKE_REACH 25.0

// Written by the litter passes, read by the indirect draws and the CPU (pick answer, fallen pieces,
// branches to wake).
layout(std430, set=0, binding=197) buffer LitterDraw {
	uvec4 args[LITTER_MESH_COUNT]; // VkDrawIndirectCommand per mesh
	uint drift[4];                 // x litter washed off (1e-4 items), y taken up by the wrack this frame
	vec4 pick[4];                  // litter_pick: (position, scale), rotation, (kind, variant, key bits, found), (distance)
	uint fallen[4];                // x pieces that lost their ground this frame (zeroed before the cull)
	vec4 fallenPieces[LITTER_FALL_SLOTS * 3u]; // per piece: (mesh origin, scale), rotation, (kind, variant, key bits, 1)
	uint woken[4];                 // x branches near the player found this frame (zeroed before the wake)
	vec4 wokenPieces[LITTER_WAKE_SLOTS * 3u]; // per branch: as fallenPieces
	vec4 instances[];              // LITTER_INSTANCE_VEC4 per drawn item, LITTER_MAX_PER_MESH per mesh
} uLitterDraw;

// The procedural meshes (src/world/ground_cover/litter_mesh.rs).
layout(std430, set=0, binding=198) readonly buffer LitterMeshes {
	uvec4 meshInfo[LITTER_MESH_COUNT];  // first vertex, vertex count, kind, variant
	vec4 meshBounds[LITTER_MESH_COUNT]; // half length (x), height (y), half width (z)
	vec4 vertices[];                    // (position, u), (normal, v)
} uLitterMeshes;

struct LitterItem {
	vec2 xz;
	float yaw;
	float scale;
	uint kind;
	uint variant;
	uint key;
	float seed;
};

uvec3 litterPcg(uvec3 v) {
	v = v * 1664525u + 1013904223u;
	v.x += v.y * v.z;
	v.y += v.z * v.x;
	v.z += v.x * v.y;
	v ^= v >> 16u;
	v.x += v.y * v.z;
	v.y += v.z * v.x;
	v.z += v.x * v.y;
	return v;
}

vec3 litterRandom(ivec2 cell, uint salt) {
	return vec3(litterPcg(uvec3(uvec2(cell + 8192), salt))) * (1.0 / 4294967296.0);
}

float litterCell(int layer) { return layer == 0 ? LITTER_CELL_0 : (layer == 1 ? LITTER_CELL_1 : LITTER_CELL_2); }

// Radius around the camera in which a layer is drawn: large pieces farther.
float litterReach(int layer) {
	float reach = groundDrawDistance();
	return layer == 0 ? reach : (layer == 1 ? reach * 1.3 : reach * 2.0);
}

// Key of an item: bit 31, layer, cell. Mirrored by src/world/ground_cover/taken.rs.
uint litterKey(int layer, ivec2 cell) {
	return 0x80000000u | (uint(layer) << 28u) | (uint(cell.y + 8192) << 14u) | uint(cell.x + 8192);
}

uint litterSlot(uint key) { return (key * 2654435761u) >> 20u; }

// Was the item of this key taken from the ground (picked up, now a body or lying elsewhere)?
bool litterTaken(uint key) {
	uint slot = litterSlot(key);
	for (int i = 0; i < 16; i++) {
		uint stored = uGround.taken[slot];
		if (stored == key) {
			return true;
		}
		if (stored == 0u) {
			return false;
		}
		slot = (slot + 1u) & uint(GROUND_TAKEN_SLOTS - 1);
	}
	return false;
}

// The kinds of a layer: up to three, their slice of the random number, their amount on the ground
// (from the ground map litter channels) and what the wrack line adds.
void litterLayerKinds(int layer, out uvec3 kinds, out vec3 slices) {
	if (layer == 0) {
		kinds = uvec3(LITTER_LEAFLET, LITTER_LEAF, LITTER_CHIP);
		slices = vec3(0.5, 0.25, 0.12);
	} else if (layer == 1) {
		kinds = uvec3(LITTER_TWIG, LITTER_HUSK, LITTER_TWIG);
		slices = vec3(0.35, 0.25, 0.0);
	} else {
		kinds = uvec3(LITTER_FROND, LITTER_BRANCH, LITTER_COCONUT);
		slices = vec3(0.35, 0.2, 0.3);
	}
}

vec3 litterLayerAmounts(int layer, vec4 litter, float canopy) {
	if (layer == 0) {
		return vec3(litter.r * (0.4 + 0.6 * canopy), litter.r, litter.g * 0.8);
	}
	if (layer == 1) {
		return vec3(litter.g, litter.a * 0.85 + 0.1 * litter.g, 0.0);
	}
	return vec3(litter.b, litter.g * 0.9, litter.a);
}

vec3 litterLayerWrack(int layer) {
	return layer == 0 ? vec3(0.7, 0.0, 0.6) : (layer == 1 ? vec3(0.7, 0.5, 0.0) : vec3(0.15, 0.25, 0.1));
}

vec3 litterLayerMobility(uvec3 kinds) {
	return vec3(LITTER_MOBILITY[kinds.x], LITTER_MOBILITY[kinds.y], LITTER_MOBILITY[kinds.z]);
}

// Amount of each kind of the layer at xz, 0..1.
vec3 litterAmounts(int layer, vec2 xz, uvec3 kinds) {
	vec2 uv = groundUv(xz);
	vec4 litter = textureLod(uLitterMap, uv, 0.0);
	float canopy = textureLod(uGroundMap, uv, 0.0).b;
	vec2 wash = textureLod(uLitterWash, uv, 0.0).xy;
	vec3 base = litterLayerAmounts(layer, litter, canopy) * (1.0 - wash.x * litterLayerMobility(kinds));
	return clamp((base + litterLayerWrack(layer) * wash.y) * groundLitterDensity(), 0.0, 1.0);
}

// The item of a cell, if there is one (taken items included: see litterTaken).
bool litterItem(int layer, ivec2 cell, out LitterItem item) {
	float size = litterCell(layer);
	vec3 a = litterRandom(cell, uint(layer) * 3u + 11u);
	float jitter = layer == 2 ? 0.3 : 0.8;
	item.xz = (vec2(cell) + 0.5 + (a.xy - 0.5) * jitter) * size;
	uvec3 kinds;
	vec3 slices;
	litterLayerKinds(layer, kinds, slices);
	vec3 amounts = litterAmounts(layer, item.xz, kinds);
	float start = 0.0;
	int chosen = -1;
	for (int k = 0; k < 3; k++) {
		if (a.z >= start && a.z < start + slices[k] * amounts[k]) {
			chosen = k;
		}
		start += slices[k];
	}
	if (chosen < 0) {
		return false;
	}
	vec3 b = litterRandom(cell, uint(layer) * 3u + 12u);
	item.kind = kinds[chosen];
	item.yaw = b.x * 6.2831853;
	item.scale = mix(LITTER_SCALE_MIN[item.kind], LITTER_SCALE_MAX[item.kind], b.y);
	item.variant = min(uint(b.z * float(LITTER_VARIANTS[item.kind])), LITTER_VARIANTS[item.kind] - 1u);
	item.key = litterKey(layer, cell);
	item.seed = fract(a.x * 7.13 + b.z * 3.71);
	return true;
}

uint litterMesh(uint kind, uint variant) { return LITTER_FIRST[kind] + variant; }

vec3 litterBounds(uint kind, uint variant) { return uLitterMeshes.meshBounds[litterMesh(kind, variant)].xyz; }

vec4 litterYawQuat(float yaw) { return vec4(0.0, sin(0.5 * yaw), 0.0, cos(0.5 * yaw)); }

vec3 litterRotate(vec4 q, vec3 v) {
	vec3 t = 2.0 * cross(q.xyz, v);
	return v + q.w * t + cross(q.xyz, t);
}

vec4 litterQuatMul(vec4 a, vec4 b) {
	return vec4(a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz), a.w * b.w - dot(a.xyz, b.xyz));
}

// Shortest rotation taking +Y onto n.
vec4 litterTiltQuat(vec3 n) {
	vec3 axis = vec3(n.z, 0.0, -n.x);
	float c = clamp(n.y, -1.0, 1.0);
	float s = length(axis);
	if (s < 1e-5) {
		return vec4(0.0, 0.0, 0.0, 1.0);
	}
	float angle = acos(c);
	return vec4(axis / s * sin(0.5 * angle), cos(0.5 * angle));
}

#endif
