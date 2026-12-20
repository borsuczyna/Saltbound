// Height changes of the sand from outside the sand passes: grains that come to rest, and held sand
// cut out of the beach. OWNER: particle system. Any compute pass may change the sand through this
// file; sand_particle_deposit.comp adds the changes of a frame to the main grid and clears them.
//
// Every change is counted in steps of SAND_CHANGE_UNIT metres over one texel of the fine relief
// (integer atomics, stochastic rounding keeps it unbiased), so volume is conserved exactly:
// - iSandCellChange sums them per cell of the main grid, which takes the change over first;
// - near the visitor, where the main grid hands its changes to the fine relief, iSandFineChange
//   keeps them per relief texel as well, and the cell's change goes into RG32_HIDDEN: the fine
//   relief takes the blurred share out again and puts the exact shape in (relief_refine.comp).
// Every change also grows the dirty box of cells in the particle control block, which bounds the
// apply pass.
// Sand laid down carries its soil share (grains of soil dug in the grove stay soil where they land):
// iSandCellSoil sums, per cell of the main grid, the steps of the laid sand weighted by their soil
// share, and the apply pass mixes that into the soil tracer by mass (soil_layers.glsl soilLaid).
// Requires: SAND_PARTICLES_WRITABLE defined before including.
#ifndef SAND_DEPOSIT_GLSL
#define SAND_DEPOSIT_GLSL

#include "sand_relief.glsl"
#include "sand_particles.glsl"

// Soil steps of the sand laid on each cell of the main grid in this frame (r32i, sand cells): the
// steps of iSandCellChange weighted by the soil share of what landed. Cleared by the apply pass.
layout(set=0, binding=210, r32i) uniform iimage2D iSandCellSoil;

// Metres of height over one relief texel per step of the change images (SAND_CHANGE_UNIT in the
// relief passes).
const float SAND_CHANGE_STEP = 1.0e-6;
// Texels of the fine relief per side of the domain (src/sim/sand_relief/window.rs PAGES * SIDE).
const float SAND_RELIEF_TEXELS_PER_DOMAIN = 24576.0;

float sandChangeTexel() { return G.sim.x / SAND_RELIEF_TEXELS_PER_DOMAIN; }

// Integer steps for a real amount, rounded up with probability equal to the fraction.
int sandStochasticSteps(float amount, float randomValue) {
	float whole = floor(abs(amount));
	int steps = int(whole) + (randomValue < abs(amount) - whole ? 1 : 0);
	return amount < 0.0 ? -steps : steps;
}

void sandGrowDepositBox(ivec2 low, ivec2 high) {
	atomicMin(sandParticleControl.words[SAND_WORD_COARSE_BOX + 0u], uint(max(low.x, 0)));
	atomicMin(sandParticleControl.words[SAND_WORD_COARSE_BOX + 1u], uint(max(low.y, 0)));
	atomicMax(sandParticleControl.words[SAND_WORD_COARSE_BOX + 2u], uint(max(high.x, 0)));
	atomicMax(sandParticleControl.words[SAND_WORD_COARSE_BOX + 3u], uint(max(high.y, 0)));
}

ivec2 sandChangeCell(vec2 worldXZ) {
	int cells = int(G.sim.y + 0.5);
	return clamp(ivec2(floor((worldXZ / G.sim.x + 0.5) * float(cells))), ivec2(0), ivec2(cells - 1));
}

// Does the fine relief take the changes of this cell over? Where the main grid hands its changes to
// it: in the middle of its window, with room for the spline around the cell.
bool sandFineCell(ivec2 cell) {
	if (!sandReliefOn()) {
		return false;
	}
	vec2 centre = ((vec2(cell) + 0.5) / G.sim.y - 0.5) * G.sim.x;
	float reach = 0.25 * sandReliefSize() - 0.3 - 3.0 * G.sim.z;
	return all(lessThanEqual(abs(centre - G.detail.xy), vec2(reach)));
}

// Changes the sand on the relief texel `texel` (counted from the world origin) by `steps`, of which
// `soilSteps` are soil (laid sand only; a cut lays open what is below, see the apply pass).
void sandChangeWithSoil(ivec2 texel, int steps, int soilSteps) {
	if (steps == 0) {
		return;
	}
	vec2 worldXZ = (vec2(texel) + 0.5) * sandChangeTexel();
	ivec2 cell = sandChangeCell(worldXZ);
	imageAtomicAdd(iSandCellChange, cell, steps);
	if (soilSteps != 0) {
		imageAtomicAdd(iSandCellSoil, cell, soilSteps);
	}
	if (sandFineCell(cell)) {
		ivec2 slot = texel & ivec2(int(G.detail.w + 0.5) - 1);
		imageAtomicAdd(iSandFineChange, slot, steps);
	}
	sandGrowDepositBox(cell, cell);
}

// Changes the sand on the relief texel `texel` by `steps` of the sand that lies there.
void sandChangeAt(ivec2 texel, int steps) {
	sandChangeWithSoil(texel, steps, 0);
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

// Deposits a volume of sand (m^3) with the soil share `soil` (0..1) at a world XZ position over 4 x 4
// relief texels (about 2.6 cm), so that landed sand forms a smooth surface. `randomValue` in [0, 1).
void sandDepositVolume(vec2 worldXZ, float volume, float soil, float randomValue) {
	if (volume <= 0.0) {
		return;
	}
	float texel = sandChangeTexel();
	int total = sandStochasticSteps(volume / (texel * texel) / SAND_CHANGE_STEP, randomValue);
	vec2 texelPosition = worldXZ / texel - 0.5;
	ivec2 firstTexel = ivec2(floor(texelPosition)) - 1;
	vec2 fraction = fract(texelPosition);
	vec4 weightsX = sandSplineWeights(fraction.x);
	vec4 weightsY = sandSplineWeights(fraction.y);

	// Integer shares; the rounding remainder goes to a central tap so the sum is exact. The soil of
	// each tap follows its share (rounded up by the same random value, so it stays unbiased).
	int distributed = 0;
	int shares[16];
	for (int index = 0; index < 16; index++) {
		shares[index] = int(floor(float(total) * weightsX[index % 4] * weightsY[index / 4]));
		distributed += shares[index];
	}
	shares[5] += total - distributed;
	float share = clamp(soil, 0.0, 1.0);
	for (int index = 0; index < 16; index++) {
		int soilSteps = share > 0.0 ? sandStochasticSteps(float(shares[index]) * share, randomValue) : 0;
		sandChangeWithSoil(firstTexel + ivec2(index % 4, index / 4), shares[index], soilSteps);
	}
	atomicAdd(sandParticleControl.words[SAND_WORD_DEPOSITED_VOLUME], uint(volume * 1.0e9 + 0.5));
}

#endif
