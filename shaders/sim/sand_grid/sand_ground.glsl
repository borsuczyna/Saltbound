// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/ground.wgsl
//
// The undisturbed beach and the water inside the ground, on a coarse grid (GROUND_CELLS).
//
// ground: x = water table, m
//         y = foot of the slopes around: the lowest sand within a metre, m. A bank stands as high as
//             it rises above it, see sandCulmann in sand_law.glsl.
//         z = wiping by running water so far, exponent without unit
//         w = how far the beach lies below its original profile, smooth over a metre or two, m
//
// Shared by sand_ground_fill, sand_ground_soak and sand_ground_seep.
#ifndef SAND_GROUND_GLSL
#define SAND_GROUND_GLSL

#include "sand_grid_common.glsl"

layout(local_size_x = 8, local_size_y = 8) in;

int groundOut() { return simWrite(RGBA32_GROUND, PAIR_GROUND); }

#endif
