// The bend field (binding 185): how far grass and shrubs lean, one damped spring per cell of a
// square window that follows the camera (flora_bend.comp). Cells are stored toroidally by their
// world cell, with the cell's key, so the window scrolls without copying: a cell that comes into
// view starts at rest in the current wind.
//
// Cell: x = lean (packHalf2x16, tip angle in units of a typical stem's give), y = lean rate,
//       z = key of the world cell it holds.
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

int floraBendSlot(ivec2 cell) {
	int size = floraBendCellsPerSide();
	ivec2 wrapped = cell & ivec2(size - 1);
	return wrapped.y * size + wrapped.x;
}

ivec2 floraBendWindowCell() {
	return ivec2(floor(floraFrame.bend.xy / floraFrame.bend.z + 0.5));
}

vec2 floraBendCell(ivec2 cell) {
	ivec2 local = cell - floraBendWindowCell();
	int size = floraBendCellsPerSide();
	if (any(lessThan(local, ivec2(0))) || any(greaterThanEqual(local, ivec2(size)))) {
		return vec2(0.0);
	}

	uvec4 stored = floraBendCells[floraBendSlot(cell)];
	return stored.z == floraBendKey(cell) ? unpackHalf2x16(stored.x) : vec2(0.0);
}

// Lean at a world position, bilinear between the four nearest cells.
vec2 floraBendAt(vec2 worldXZ) {
	if (floraFrame.bend.w < 1.0) {
		return vec2(0.0);
	}

	vec2 position = worldXZ / floraFrame.bend.z - 0.5;
	ivec2 base = ivec2(floor(position));
	vec2 blend = position - vec2(base);
	vec2 lower = mix(floraBendCell(base), floraBendCell(base + ivec2(1, 0)), blend.x);
	vec2 upper = mix(floraBendCell(base + ivec2(0, 1)), floraBendCell(base + ivec2(1, 1)), blend.x);
	return mix(lower, upper, blend.y);
}

#endif
