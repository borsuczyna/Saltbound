// Deposition of loose sand volume into the heightfield through the deposit images.
// OWNER: particle system. Any compute pass may deposit with sandDepositVolume(); the particle
// system adds the accumulated images to iSandDetail (inside the detail window) or to the sim
// height of the main sand grid (outside it) and clears them once per frame, before the detail RESOLVE.
//
// Contract: write the deposit images ONLY through this file. Every deposit also grows the dirty
// boxes in the particle control block, which bound the apply pass (nothing else is visited).
//
// Volume is conserved: the volume is converted into integer height units (1e-6 m per texel or
// cell, stochastic rounding keeps it unbiased) and every unit lands in exactly one texel/cell.
// Requires: SAND_PARTICLES_WRITABLE defined before including.
#ifndef SAND_DEPOSIT_GLSL
#define SAND_DEPOSIT_GLSL

#include "sand_detail.glsl"
#include "sand_particles.glsl"

// Integer units for a real amount, rounded up with probability equal to the fraction.
uint sandStochasticUnits(float amount, float randomValue) {
	float whole = floor(amount);

	return uint(whole) + (randomValue < amount - whole ? 1u : 0u);
}

void sandGrowDepositBox(uint firstWord, ivec2 low, ivec2 high) {
	atomicMin(sandParticleControl.words[firstWord + 0u], uint(max(low.x, 0)));
	atomicMin(sandParticleControl.words[firstWord + 1u], uint(max(low.y, 0)));
	atomicMax(sandParticleControl.words[firstWord + 2u], uint(max(high.x, 0)));
	atomicMax(sandParticleControl.words[firstWord + 3u], uint(max(high.y, 0)));
}

// Adds `units` (1e-6 m of height) to one sim cell outside the detail window. Cells inside the
// window would be overwritten by the RESOLVE pass, so their share is spread over the cell's
// detail block instead (same height everywhere = same mean).
void sandDepositCell(ivec2 cell, uint units) {
	if (units == 0u) {
		return;
	}

	cell = clampCell(cell);
	if (detailCellInWindow(cell)) {
		ivec2 firstTexel = cell * DETAIL_TEXELS_PER_CELL;
		for (int index = 0; index < DETAIL_TEXELS_PER_CELL * DETAIL_TEXELS_PER_CELL; index++) {
			ivec2 texel = firstTexel + ivec2(index % DETAIL_TEXELS_PER_CELL, index / DETAIL_TEXELS_PER_CELL);
			imageAtomicAdd(iSandDeposit, detailSlot(texel), units);
		}
		sandGrowDepositBox(SAND_WORD_DETAIL_BOX, firstTexel, firstTexel + DETAIL_TEXELS_PER_CELL - 1);
		return;
	}

	imageAtomicAdd(iCoarseDeposit, cell, units);
	sandGrowDepositBox(SAND_WORD_COARSE_BOX, cell, cell);
}

// Uniform cubic B-spline weights: a smooth bump four taps wide whose weights sum to one.
vec4 sandSplineWeights(float t) {
	float t2 = t * t;
	float t3 = t2 * t;

	return vec4(
		(1.0 - 3.0 * t + 3.0 * t2 - t3) / 6.0,
		(3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
		(-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
		t3 / 6.0
	);
}

// Splats a volume over 4 x 4 detail texels (about 5 cm) so landed sand forms a smooth surface.
void sandDepositDetail(vec2 worldXZ, float volume, float randomValue) {
	float texelArea = detailTexelSize() * detailTexelSize();
	uint totalUnits = sandStochasticUnits(volume / texelArea * DETAIL_DEPOSIT_SCALE, randomValue);
	vec2 texelPosition = worldToDetailTexel(worldXZ) - 0.5;
	ivec2 firstTexel = ivec2(floor(texelPosition)) - 1;
	vec2 fraction = fract(texelPosition);
	vec4 weightsX = sandSplineWeights(fraction.x);
	vec4 weightsY = sandSplineWeights(fraction.y);

	// Integer shares; the rounding remainder goes to the central tap so the sum is exact.
	uint distributed = 0u;
	uint shares[16];
	for (int index = 0; index < 16; index++) {
		float weight = weightsX[index % 4] * weightsY[index / 4];
		shares[index] = uint(floor(float(totalUnits) * weight));
		distributed += shares[index];
	}
	shares[5] += totalUnits - distributed;

	for (int index = 0; index < 16; index++) {
		ivec2 texel = firstTexel + ivec2(index % 4, index / 4);
		if (detailTexelInWindow(texel)) {
			if (shares[index] > 0u) {
				imageAtomicAdd(iSandDeposit, detailSlot(texel), shares[index]);
			}
		} else {
			// Height on one texel spread over its whole cell: 1/64 of the units (unbiased).
			float cellUnits = float(shares[index]) / float(DETAIL_TEXELS_PER_CELL * DETAIL_TEXELS_PER_CELL);
			sandDepositCell(texel / DETAIL_TEXELS_PER_CELL, sandStochasticUnits(cellUnits, fract(randomValue * 7.13 + float(index) * 0.618)));
		}
	}

	sandGrowDepositBox(SAND_WORD_DETAIL_BOX, firstTexel, firstTexel + 3);
}

// Bilinear splat over the four nearest sim cells (outside the detail window).
void sandDepositCoarse(vec2 worldXZ, float volume, float randomValue) {
	float cellArea = cellSize() * cellSize();
	uint totalUnits = sandStochasticUnits(volume / cellArea * DETAIL_DEPOSIT_SCALE, randomValue);
	vec2 cellPosition = worldToCell(worldXZ);
	ivec2 firstCell = ivec2(floor(cellPosition));
	vec2 fraction = fract(cellPosition);
	vec4 weights = vec4((1.0 - fraction.x) * (1.0 - fraction.y), fraction.x * (1.0 - fraction.y), (1.0 - fraction.x) * fraction.y, fraction.x * fraction.y);

	uint shares[4];
	uint distributed = 0u;
	for (int index = 0; index < 4; index++) {
		shares[index] = uint(floor(float(totalUnits) * weights[index]));
		distributed += shares[index];
	}
	shares[0] += totalUnits - distributed;

	for (int index = 0; index < 4; index++) {
		sandDepositCell(firstCell + ivec2(index % 2, index / 2), shares[index]);
	}
}

// Deposits a volume of sand (m^3) at a world XZ position. `randomValue` in [0, 1).
void sandDepositVolume(vec2 worldXZ, float volume, float randomValue) {
	if (volume <= 0.0) {
		return;
	}

	ivec2 centreTexel = detailTexelAt(worldXZ);
	if (detailTexelInWindow(centreTexel)) {
		sandDepositDetail(worldXZ, volume, randomValue);
	} else {
		sandDepositCoarse(worldXZ, volume, randomValue);
	}

	atomicAdd(sandParticleControl.words[SAND_WORD_DEPOSITED_VOLUME], uint(volume * 1.0e9 + 0.5));
}

#endif
