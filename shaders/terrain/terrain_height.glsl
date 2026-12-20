// Smooth sim heightfield: Catmull-Rom bicubic height and analytic slope from four
// texture gathers. Interpolates the sim texels exactly, so the far field stays consistent
// with the simulation while the near field avoids bilinear creases.
#ifndef TERRAIN_HEIGHT_GLSL
#define TERRAIN_HEIGHT_GLSL

#include "terrain_common.glsl"

struct BaseHeight {
	float height;
	vec2 slope;      // dh/dx, dh/dz
};

void catmullRomWeights(float t, out vec4 weights, out vec4 derivatives) {
	float t2 = t * t;
	float t3 = t2 * t;
	weights = vec4(-0.5 * t3 + t2 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, -1.5 * t3 + 2.0 * t2 + 0.5 * t, 0.5 * t3 - 0.5 * t2);
	derivatives = vec4(-1.5 * t2 + 2.0 * t - 0.5, 4.5 * t2 - 5.0 * t, -4.5 * t2 + 4.0 * t + 0.5, 1.5 * t2 - t);
}

BaseHeight sampleBaseHeight(vec2 worldXZ) {
	vec2 cellPosition = worldToCell(worldXZ);
	vec2 baseCell = floor(cellPosition);
	vec2 fraction = cellPosition - baseCell;
	float inverseSize = 1.0 / G.sim.y;

	// Texel-space gather positions sit on texel corners between the four tap columns / rows.
	vec2 low = (baseCell) * inverseSize;
	vec2 high = (baseCell + 2.0) * inverseSize;
	int sand = simSandSlot();
	vec4 gatherLowLow = textureGather(uSimR32[sand], vec2(low.x, low.y), 0);
	vec4 gatherHighLow = textureGather(uSimR32[sand], vec2(high.x, low.y), 0);
	vec4 gatherLowHigh = textureGather(uSimR32[sand], vec2(low.x, high.y), 0);
	vec4 gatherHighHigh = textureGather(uSimR32[sand], vec2(high.x, high.y), 0);

	// rows[row] = heights of columns i0-1 .. i0+2 on that row (row 0 = j0-1).
	vec4 rows[4];
	rows[0] = vec4(gatherLowLow.w, gatherLowLow.z, gatherHighLow.w, gatherHighLow.z);
	rows[1] = vec4(gatherLowLow.x, gatherLowLow.y, gatherHighLow.x, gatherHighLow.y);
	rows[2] = vec4(gatherLowHigh.w, gatherLowHigh.z, gatherHighHigh.w, gatherHighHigh.z);
	rows[3] = vec4(gatherLowHigh.x, gatherLowHigh.y, gatherHighHigh.x, gatherHighHigh.y);

	vec4 weightsX, derivativesX, weightsY, derivativesY;
	catmullRomWeights(fraction.x, weightsX, derivativesX);
	catmullRomWeights(fraction.y, weightsY, derivativesY);

	vec4 rowValue;
	vec4 rowDerivative;
	for (int row = 0; row < 4; row++) {
		rowValue[row] = dot(rows[row], weightsX);
		rowDerivative[row] = dot(rows[row], derivativesX);
	}

	BaseHeight result;
	result.height = dot(rowValue, weightsY);
	result.slope = vec2(dot(rowDerivative, weightsY), dot(rowValue, derivativesY)) / cellSize();

	return result;
}

#endif
