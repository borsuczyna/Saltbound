// The soil share of the surface inside sand_evolve: the tracer travels with the sand that water
// carries and that slides (top layer mixing, soilMix), soil resists the water (soilWash), and sand
// that leaves lays open the layer below (soilBelow). The fluxes stay those of the sand: both sides of
// a face evaluate the same flux, so sand is neither made nor lost; the soil only scales the flux by
// the erodibility of the side it leaves (less again where the roots of a tree hold it).
//
// Requires sand_evolve_flux.glsl.
#ifndef SOIL_EVOLVE_GLSL
#define SOIL_EVOLVE_GLSL

#include "root_evolve.glsl"

shared float wSoil[2][576];

// Sand carried by water through the face between i and j (i < j), in metres, slowed where it leaves
// soil or roots.
float soilWash(uint i, uint j, uint axis) {
	float flux = sandWash(i, j, axis);
	if (flux == 0.0) {
		return 0.0;
	}
	uint from = flux > 0.0 ? i : j;
	return flux * soilErodibility(soilEffect(wSoil[0][from])) * rootErodibility(from);
}

// The soil share of cell k after the faces (w, e, n, s) brought sand in (positive) or took it out,
// reading layer b.
float soilArrives(uint b, uint k, vec4 faces) {
	vec4 their = vec4(wSoil[b][k - 1u], wSoil[b][k + 1u], wSoil[b][k - 24u], wSoil[b][k + 24u]);
	return soilMix(wSoil[b][k], max(faces, vec4(0.0)), their);
}

#endif
