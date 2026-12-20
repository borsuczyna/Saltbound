// The roots of the trees inside sand_evolve: the hold of every cell of the region (sand_roots.glsl),
// which makes the sand there stand (sandRootStrength) and keeps running water from carrying it off.
// Both sides of a face read the same cell, so the fluxes stay those of the sand.
#ifndef ROOT_EVOLVE_GLSL
#define ROOT_EVOLVE_GLSL

#include "sand_roots.glsl"

shared float wRoots[576];

// Share of the sand that water carries through a face out of cell k.
float rootErodibility(uint k) {
	return sandRootErodibility(wRoots[k]);
}

#endif
