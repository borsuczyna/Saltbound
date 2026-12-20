// The bend field (binding 185): how far grass and shrubs lean, two damped springs per cell of a
// square window that follows the camera (flora_bend.comp): the lean in the wind, under the feet and
// the rocks, and the lean in the drag of the swash. Cells are stored toroidally by their world cell,
// with the cell's key, so the window scrolls without copying: a cell that comes into view starts at
// rest in the current wind and water.
//
// Cell, two uvec4: [0] x = lean (packHalf2x16, tip angle in units of a typical stem's give),
//                      y = lean rate, z = key of the world cell it holds, w = 1 once written;
//                  [1] x = lean in the water, y = its rate.
#ifndef FLORA_BEND_GLSL
#define FLORA_BEND_GLSL

#include "flora_frame.glsl"

#ifdef FLORA_BEND_WRITER
layout(std430, set=0, binding=185) buffer FloraBendBuffer {
#else
layout(std430, set=0, binding=185) readonly buffer FloraBendBuffer {
#endif
	uvec4 floraBendCells[];
};

int floraBendCellsPerSide() {
	return int(floraFrame.bend.w + 0.5);
}

uint floraBendKey(ivec2 cell) {
	return (uint(cell.x) & 0xffffu) | ((uint(cell.y) & 0xffffu) << 16);
}

// Words of a cell in floraBendCells.
const int FLORA_BEND_WORDS = 2;
const int FLORA_BEND_WIND = 0;
const int FLORA_BEND_WATER = 1;

int floraBendSlot(ivec2 cell) {
	int size = floraBendCellsPerSide();
	ivec2 wrapped = cell & ivec2(size - 1);
	return wrapped.y * size + wrapped.x;
}

ivec2 floraBendWindowCell() {
	return ivec2(floor(floraFrame.bend.xy / floraFrame.bend.z + 0.5));
}

// One of the two leans of a cell (`part`: FLORA_BEND_WIND or FLORA_BEND_WATER).
vec2 floraBendCell(ivec2 cell, int part) {
	ivec2 local = cell - floraBendWindowCell();
	int size = floraBendCellsPerSide();
	if (any(lessThan(local, ivec2(0))) || any(greaterThanEqual(local, ivec2(size)))) {
		return vec2(0.0);
	}

	int slot = floraBendSlot(cell) * FLORA_BEND_WORDS;
	if (floraBendCells[slot].z != floraBendKey(cell)) {
		return vec2(0.0);
	}
	return unpackHalf2x16(floraBendCells[slot + part].x);
}

// A lean at a world position, bilinear between the four nearest cells.
vec2 floraBendSample(vec2 worldXZ, int part) {
	if (floraFrame.bend.w < 1.0) {
		return vec2(0.0);
	}

	vec2 position = worldXZ / floraFrame.bend.z - 0.5;
	ivec2 base = ivec2(floor(position));
	vec2 blend = position - vec2(base);
	vec2 lower = mix(floraBendCell(base, part), floraBendCell(base + ivec2(1, 0), part), blend.x);
	vec2 upper = mix(floraBendCell(base + ivec2(0, 1), part), floraBendCell(base + ivec2(1, 1), part), blend.x);
	return mix(lower, upper, blend.y);
}

// Lean in the wind, under the feet and the rocks.
vec2 floraBendAt(vec2 worldXZ) {
	return floraBendSample(worldXZ, FLORA_BEND_WIND);
}

// Lean in the drag of the swash and the waves, along the flow: about 1 in a few cm of water running
// at 1 m/s, up to 2.4 (laid flat) in a strong uprush.
vec2 floraWaterBendAt(vec2 worldXZ) {
	return floraBendSample(worldXZ, FLORA_BEND_WATER);
}

#endif
