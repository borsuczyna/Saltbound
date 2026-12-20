// Shallow granular layer of the particles resting on or sliding over a surface (rock or sand).
//
// Sliding and residue particles splat their volume into a hashed 2D grid (world XZ, 1.2 cm
// cells, no bounds), giving the layer thickness h(x, z) above the surface they lie on. Sliding
// particles feel the layer as a pressure gradient (-g grad h, as in shallow granular flow /
// Savage-Hutter), so a landed mass spreads into a sheet, flows and piles up at its angle of
// repose. Flying particles land on top of the layer (surface + h), so sand stacks.
//
// Buffer (binding 108): 2 uint per hash slot, fixed point 1e-6 m of thickness:
//   [2 s] = all surface particles, [2 s + 1] = residue particles only. Cleared every frame.
#ifndef SAND_PARTICLE_LAYER_GLSL
#define SAND_PARTICLE_LAYER_GLSL

#include "bindings.glsl"

const float LAYER_CELL_SIZE = 0.012;
const uint LAYER_TABLE_SIZE = 1u << 18;
const float LAYER_UNITS_PER_METRE = 1.0e6;
// Thickness beyond which the layer is not trusted (hash collisions, steep flanks).
const float LAYER_MAX_THICKNESS = 0.15;

layout(std430, set=0, binding=108) buffer SandParticleLayer {
	uint units[];
} sandParticleLayer;

uint layerSlot(ivec2 cell) {
	uint key = uint(cell.x) * 73856093u ^ uint(cell.y) * 19349663u;
	key ^= key >> 13;
	key *= 0x5bd1e995u;
	key ^= key >> 15;

	return key & (LAYER_TABLE_SIZE - 1u);
}

// Bilinear splat of a particle volume into the layer (channel 0 = all, 1 = residue).
void layerSplat(vec2 worldXZ, float volume, bool residue) {
	vec2 cellPosition = worldXZ / LAYER_CELL_SIZE - 0.5;
	ivec2 firstCell = ivec2(floor(cellPosition));
	vec2 fraction = cellPosition - vec2(firstCell);
	float units = volume / (LAYER_CELL_SIZE * LAYER_CELL_SIZE) * LAYER_UNITS_PER_METRE;
	vec4 weights = vec4((1.0 - fraction.x) * (1.0 - fraction.y), fraction.x * (1.0 - fraction.y), (1.0 - fraction.x) * fraction.y, fraction.x * fraction.y);

	for (int index = 0; index < 4; index++) {
		uint slot = layerSlot(firstCell + ivec2(index % 2, index / 2));
		uint share = uint(units * weights[index] + 0.5);
		atomicAdd(sandParticleLayer.units[2u * slot], share);
		if (residue) {
			atomicAdd(sandParticleLayer.units[2u * slot + 1u], share);
		}
	}
}

vec2 layerCell(ivec2 cell) {
	uint slot = layerSlot(cell);

	return vec2(sandParticleLayer.units[2u * slot], sandParticleLayer.units[2u * slot + 1u]) / LAYER_UNITS_PER_METRE;
}

// Bilinear layer thickness (m): x = all surface particles, y = residue only.
vec2 layerThickness(vec2 worldXZ) {
	vec2 cellPosition = worldXZ / LAYER_CELL_SIZE - 0.5;
	ivec2 firstCell = ivec2(floor(cellPosition));
	vec2 fraction = cellPosition - vec2(firstCell);

	vec2 bottom = mix(layerCell(firstCell), layerCell(firstCell + ivec2(1, 0)), fraction.x);
	vec2 top = mix(layerCell(firstCell + ivec2(0, 1)), layerCell(firstCell + ivec2(1, 1)), fraction.x);

	return min(mix(bottom, top, fraction.y), vec2(LAYER_MAX_THICKNESS));
}

// Gradient (d/dx, d/dz) of the total layer thickness, central differences `offset` apart.
vec2 layerGradientAt(vec2 worldXZ, float offset) {
	float left = layerThickness(worldXZ - vec2(offset, 0.0)).x;
	float right = layerThickness(worldXZ + vec2(offset, 0.0)).x;
	float back = layerThickness(worldXZ - vec2(0.0, offset)).x;
	float front = layerThickness(worldXZ + vec2(0.0, offset)).x;

	return vec2(right - left, front - back) / (2.0 * offset);
}

// Pressure gradient of the layer: the one-cell difference keeps the sheet edge sharp, the
// three-cell one lets the interior of a freshly landed mass feel its rim a few frames earlier.
vec2 layerGradient(vec2 worldXZ) {
	return 0.5 * (layerGradientAt(worldXZ, LAYER_CELL_SIZE) + layerGradientAt(worldXZ, 3.0 * LAYER_CELL_SIZE));
}

// Broad-scale gradient (only its direction is used): points from the outside towards the
// centre of the landed mass, also deep inside it where the fine gradient is zero.
vec2 layerSpreadGradient(vec2 worldXZ) {
	return layerGradientAt(worldXZ, 4.0 * LAYER_CELL_SIZE) + layerGradientAt(worldXZ, 12.0 * LAYER_CELL_SIZE);
}

#endif
