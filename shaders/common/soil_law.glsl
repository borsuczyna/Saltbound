// How soil differs from sand in the sand simulation: the packed, root-bound grey-brown earth with
// humus under the palm grove (docs/ground_cover.md). Every rule takes the soil share of the surface
// (0 sand .. 1 soil, ground_soil.glsl) and blends between the sand law (sand_law.glsl) and soil.
//
// Soil holds together much better than sand: fine particles, organic matter and fine roots give it
// a cohesion of a few kPa dry and more when damp (moist loam 5-10 kPa), it stands steeper (friction
// angle about 40 degrees), resists running water and the wipe of the swash several times better,
// takes water in more slowly and keeps it longer. Soaked, it turns to mud: weak and runny.
//
// Requires sand_law.glsl and ground_soil.glsl. The layers of the tracer: soil_layers.glsl.
#ifndef SOIL_LAW_GLSL
#define SOIL_LAW_GLSL

#include "soil_layers.glsl"

// The tracer as the law sees it: soil switched off in the Ground panel makes everything sand again
// (the tracer itself keeps moving, so switching back restores the grove floor).
float soilEffect(float tracer) { return groundSoilOn() ? clamp(tracer, 0.0, 1.0) : 0.0; }

// Strength of a bank whose surface holds `soil`, from the strength of sand there. moisture: 0..1,
// wall: height above the foot of the slopes, depth: water above, m.
SandStrength soilStrength(SandStrength sand, float soil, float moisture, float wall, float depth) {
	if (soil <= 0.0) {
		return sand;
	}
	float under = smoothstep(0.004, 0.025, depth);
	float mud = max(smoothstep(0.86, 0.99, moisture), under);
	float c = mix(mix(3000.0, 8500.0, smoothstep(0.05, 0.45, moisture)), 1500.0, mud);
	float crit = sandCulmann(c, wall, mix(0.84, 0.45, mud));
	bool rigid = mix(float(sand.crit >= SAND_RIGID), float(crit >= SAND_RIGID), soil) >= 0.5;
	SandStrength s;
	s.crit = rigid ? SAND_RIGID : mix(sandFirm(sand.crit), sandFirm(crit), soil);
	s.rate = sand.rate * mix(1.0, 0.35, soil);
	s.soft = sand.soft * (1.0 - 0.7 * soil);
	return s;
}

// Share of the bed load that running water takes from a surface of this soil share.
float soilErodibility(float soil) { return mix(1.0, 0.16, soil); }

// Share of the wipe of fine relief (prints, walls of holes) by running water.
float soilWipeRate(float soil) { return mix(1.0, 0.2, soil); }

// Share of the drying and draining rate.
float soilDrying(float soil) { return mix(1.0, 0.4, soil); }

// Share of the water exchange through the surface (soaking in, welling out).
float soilPermeability(float soil) { return mix(1.0, 0.3, soil); }

#endif
