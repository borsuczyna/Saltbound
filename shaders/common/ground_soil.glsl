// The soil share of the sand surface (0 sand .. 1 soil), a tracer that the main sand grid moves
// with its sand (shaders/sim/sand_grid/soil_evolve.glsl). One r16f pair at the size of the main
// grid; its halves swap with the sand state (PAIR_SAND_STATE). Written by sand_init (from the ground
// map), sand_evolve and the apply pass of laid and cut sand (sand_particle_deposit.comp).
#ifndef GROUND_SOIL_GLSL
#define GROUND_SOIL_GLSL

#include "sim_images.glsl"
#include "ground_map.glsl"

layout(set=0, binding=192) uniform sampler2D uSoil[2];
layout(set=0, binding=193, r16f) uniform image2D iSoil[2];

int soilSlotIn() { return int((simParity() >> uint(PAIR_SAND_STATE)) & 1u); }
int soilSlotOut() { return 1 - soilSlotIn(); }

// Raw tracer of cell c of the main grid (whether soil is switched on or not).
float soilTracer(ivec2 c) { return texelFetch(uSoil[soilSlotIn()], c, 0).r; }

// Raw tracer at uv, filtered (whether soil is switched on or not): what sand taken there carries.
float soilTracerAt(vec2 uv) { return clamp(textureLod(uSoil[soilSlotIn()], uv, 0.0).r, 0.0, 1.0); }

// Soil share at uv as everything outside the sand step sees it: 0 when soil is switched off.
float soilShare(vec2 uv) {
	if (!groundSoilOn()) {
		return 0.0;
	}
	return clamp(textureLod(uSoil[soilSlotIn()], uv, 0.0).r, 0.0, 1.0);
}

float soilShareAt(vec2 xz) { return soilShare(groundUv(xz)); }

#endif
