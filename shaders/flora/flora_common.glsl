// Vegetation data shared by the culling, drawing and shadow shaders: packed vertices (180),
// instances (181), models (182) and the visible list (183). See src/renderer/flora/gpu_layout.rs
// for the CPU side and docs/flora.md for the overview.
#ifndef FLORA_COMMON_GLSL
#define FLORA_COMMON_GLSL

#include "flora_frame.glsl"

const uint FLORA_KIND_PALM = 0u;
const uint FLORA_KIND_YOUNG_PALM = 1u;
const uint FLORA_KIND_SHRUB = 2u;
const uint FLORA_KIND_GRASS = 3u;

const uint FLORA_BARK = 0u;
const uint FLORA_LEAF = 1u;
const uint FLORA_DRY_LEAF = 2u;
const uint FLORA_COCONUT = 3u;
const uint FLORA_SHRUB_LEAF = 4u;
const uint FLORA_STEM = 5u;
const uint FLORA_FIBRE = 6u;
const uint FLORA_GRASS = 7u;
const uint FLORA_ROOT = 8u;
const uint FLORA_RACHIS = 9u;

const float FLORA_PI = 3.14159265;

// Eight words (src/world/flora/mesh.rs, `FloraVertex`).
struct FloraVertex {
	vec3 position;
	uint normalMaterial;   // snorm8 x 3 normal, material in the top byte
	float param;           // along the part (rings of a trunk, share of a frond or leaf)
	uint acrossOcclusion;  // unorm16 across the part, unorm8 baked occlusion
	uint wind;             // unorm8: sway (height share), branch (along the frond), flutter (along the leaflet), phase
	uint tint;             // unorm8 rgb of half the tint, unorm8 extra (height share of a trunk, share along a leaflet)
};

struct FloraInstance {
	vec4 positionScale;    // foot on the sand, scale
	vec4 rotation;         // unit quaternion, model -> world
	uvec4 info;            // x = model, y = seed (float bits)
};

struct FloraModel {
	vec4 bounds;           // bounding sphere centre (model space), radius
	vec4 crown;            // crown centre (model space), radius
	vec4 shape;            // x = height, y = crown swing, z = trunk length, w = stiffness
	uvec4 info;            // x = kind, y = first view draw slot, z = first shadow draw slot, w = level height (float bits)
};

layout(std430, set=0, binding=180) readonly buffer FloraVertexBuffer {
	FloraVertex floraVertices[];
};

layout(std430, set=0, binding=181) readonly buffer FloraInstanceBuffer {
	FloraInstance floraInstances[];
};

layout(std430, set=0, binding=182) readonly buffer FloraModelBuffer {
	FloraModel floraModels[];
};

// Visible entries: x = instance, y = dither band low (unorm8) | high (unorm8) << 8 | level << 16
// (4 bits) | the heightfield's sun visibility at the foot << 20 and at the top << 26 (unorm6).
#ifdef FLORA_VISIBLE_WRITER
layout(std430, set=0, binding=183) buffer FloraVisibleBuffer {
#else
layout(std430, set=0, binding=183) readonly buffer FloraVisibleBuffer {
#endif
	uvec2 floraVisible[];
};

vec3 floraRotate(vec4 quaternion, vec3 vector) {
	return vector + 2.0 * cross(quaternion.xyz, cross(quaternion.xyz, vector) + quaternion.w * vector);
}

float floraInstanceSeed(FloraInstance instance) {
	return uintBitsToFloat(instance.info.y);
}

uint floraPackEntry(float low, float high, uint level) {
	uint lowBits = uint(clamp(low, 0.0, 1.0) * 255.0 + 0.5);
	uint highBits = uint(clamp(high, 0.0, 1.0) * 255.0 + 0.5);
	return lowBits | (highBits << 8) | (level << 16);
}

vec2 floraEntryBand(uint packed) {
	return vec2(float(packed & 0xffu), float((packed >> 8) & 0xffu)) / 255.0;
}

uint floraEntryLevel(uint packed) {
	return (packed >> 16) & 0xfu;
}

uint floraPackTerrainShadow(float foot, float top) {
	return (uint(clamp(foot, 0.0, 1.0) * 63.0 + 0.5) << 20) | (uint(clamp(top, 0.0, 1.0) * 63.0 + 0.5) << 26);
}

// The heightfield's shadow on an instance, between its foot and its top.
float floraEntryTerrainShadow(uint packed, float heightShare) {
	float foot = float((packed >> 20) & 0x3fu) / 63.0;
	float top = float((packed >> 26) & 0x3fu) / 63.0;
	return mix(foot, top, clamp(heightShare, 0.0, 1.0));
}

// Dithered level of detail crossfade: a pixel belongs to the band [low, high) of its noise.
float floraInterleavedNoise(vec2 pixel, float frame) {
	pixel += 5.588238 * mod(frame, 64.0);
	return fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));
}

bool floraDitherKeeps(uint packed, vec2 pixel) {
	vec2 band = floraEntryBand(packed);
	if (band.x <= 0.0 && band.y >= 1.0) {
		return true;
	}

	float noise = floraInterleavedNoise(pixel, floraFrame.clock.z);
	return noise >= band.x && noise < band.y;
}

#endif
