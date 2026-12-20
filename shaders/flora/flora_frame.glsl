// Per-frame state of the vegetation (binding 184): the sun shadow projection, the view and level
// of detail parameters, wind, the bend window and the player, followed by the indirect draw
// commands that flora_cull.comp fills. Written by the CPU (src/renderer/flora/gpu_layout.rs,
// `FrameHeader`) at the start of every frame; read by every shader that includes sun_shadow.glsl.
//
// Draw slots: view mesh `model * 3 + lod`, then shadow mesh `models * 3 + model * 3 + lod`. The
// grass model is the last one: its view slots are near / far tussocks, its first shadow slot the
// near tussocks.
#ifndef FLORA_FRAME_GLSL
#define FLORA_FRAME_GLSL

#include "bindings.glsl"

struct FloraDraw {
	uint indexCount;
	uint instanceCount;
	uint firstIndex;
	int vertexOffset;
	uint firstInstance;
};

#ifdef FLORA_FRAME_WRITER
layout(std430, set=0, binding=184) buffer FloraFrameBuffer {
#else
layout(std430, set=0, binding=184) readonly buffer FloraFrameBuffer {
#endif
	mat4 shadowViewProj;   // world -> sun shadow clip space (xy -1..1, z 0..1)
	vec4 shadowParams;     // x = half extent (m), y = texel size (m), z = plant layer on, w = rock layer on
	vec4 frustum[6];       // view frustum planes, xyz inward normal, w offset
	vec4 view;             // xyz = camera, w = draw distance (m)
	vec4 lod;              // x, y = switch ratios (distance / height) 0 -> 1 and 1 -> 2, z = crossfade band, w = detail
	vec4 wind;             // xy = direction the air moves to, z = force 0..2, w = metres the gusts have drifted
	vec4 clock;            // x = time (s), y = dt (s), z = frame index, w = vegetation on
	vec4 bend;             // xy = world corner of the bend window, z = cell size (m), w = cells per side
	vec4 player;           // xyz = feet, w = radius (m)
	vec4 playerVelocity;   // xyz = velocity of the feet (m/s), w = body height (m)
	vec4 counts;           // x = instances, y = models, z = distance where shadows drop to level 2, w = shadow level nearer
	vec4 grass;            // x = near tussock distance, y = grass draw distance, z = grass shadow distance, w = unused
	mat4 rockShadowViewProj; // world -> clip space of the finished rock layer (its own, coarser projection)
	vec4 rockShadow;       // x = shadow map layer holding the finished rocks (1 or 2), yzw = unused
	FloraDraw draws[];
} floraFrame;

bool floraEnabled() {
	return floraFrame.clock.w > 0.5;
}

#endif
