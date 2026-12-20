// The ground map of the island (src/world/ground_cover/ground_map.rs), baked once per island over
// the simulated domain, and the parameters of the ground cover written by the CPU every frame.
//
// uGroundMap: r soil share, g soil depth / GROUND_SOIL_DEPTH_RANGE, b canopy, a palm nearness
// uLitterMap: r fine litter (leaflets, leaves, chips), g woody litter (twigs, branches, husks),
//             b whole dry fronds, a coconuts. Also the fuel load of the ground (docs/ground_cover.md).
#ifndef GROUND_MAP_GLSL
#define GROUND_MAP_GLSL

#include "bindings.glsl"

layout(set=0, binding=190) uniform sampler2D uGroundMap;
layout(set=0, binding=191) uniform sampler2D uLitterMap;

#define GROUND_SOIL_DEPTH_RANGE 0.5
#define GROUND_DYNAMIC_ITEMS 768
#define GROUND_TAKEN_SLOTS 4096
#define GROUND_FLOOR_LAYERS 3

// Written with vkCmdUpdateBuffer before the frame's passes (src/renderer/litter/params.rs).
layout(std430, set=0, binding=196) readonly buffer GroundParams {
	vec4 settings;  // x soil on, y litter density, z draw distance (m), w wash on
	vec4 clock;     // x dt (s), y time (s), z frame, w number of dynamic items
	vec4 pickEye;   // xyz eye, w reach (m)
	vec4 pickAim;   // xyz point of the ground the reticle rests on, w 1 when there is one
	vec4 floorScan; // forest floor scans: x strength, y tiling scale, z parallax on
	// Per scan (src/renderer/litter/floor): (mean linear colour, mean height),
	// (mean roughness, mean occlusion, metres per repeat, metres of relief).
	vec4 floorLayers[GROUND_FLOOR_LAYERS * 2];
	// Litter that left the ground: bodies (branches near the player, pieces of plants that fell
	// apart, what the hands took) and the pieces that rest again, the nearest to the eye first. Three
	// vec4 per item: (position of the mesh origin, scale), rotation quaternion, (kind, variant,
	// wetness, seed).
	vec4 dynamicItems[GROUND_DYNAMIC_ITEMS * 3];
	// Keys of the items taken from the ground (open addressing, 0 = empty), see litterTaken.
	uint taken[GROUND_TAKEN_SLOTS];
} uGround;

bool groundSoilOn() { return uGround.settings.x > 0.5; }
float groundLitterDensity() { return uGround.settings.y; }
float groundDrawDistance() { return uGround.settings.z; }
bool groundWashOn() { return uGround.settings.w > 0.5; }
float groundFloorStrength() { return uGround.floorScan.x; }
float groundFloorTiling() { return uGround.floorScan.y; }
bool groundFloorParallax() { return uGround.floorScan.z > 0.5; }
vec3 groundFloorMeanColor(int layer) { return uGround.floorLayers[layer * 2].rgb; }
vec4 groundFloorMeanSurface(int layer) { return uGround.floorLayers[layer * 2 + 1]; }

vec2 groundUv(vec2 xz) { return xz / G.sim.x + 0.5; }

// Soil share, soil depth (m), canopy and palm nearness as baked by the island.
vec4 groundCoverAt(vec2 xz) {
	vec4 g = textureLod(uGroundMap, groundUv(xz), 0.0);
	return vec4(g.r, g.g * GROUND_SOIL_DEPTH_RANGE, g.b, g.a);
}

// Densities of the four litter channels as baked.
vec4 groundLitterAt(vec2 xz) { return textureLod(uLitterMap, groundUv(xz), 0.0); }

#endif
