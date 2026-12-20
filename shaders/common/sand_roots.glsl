// The roots of the trees hold the sand around their trunks: within the root plate of a palm or a
// young palm no tool digs, scoops or pushes, the sand neither slides nor washes away, and only sand
// heaped above the old surface there stays loose. Shrubs and grass have no plate: they are dug out
// and fall apart (flora_ground.comp). The hold (0 open sand .. 1 held) is drawn
// on the CPU from the planting (src/sim/sand_grid/roots.rs) into R32_ROOTS: full within a ring around
// the trunk, running out smoothly to nothing over half a metre or so.
//
// Requires nothing but the global set; works in the simulation passes and in everything drawn.
#ifndef SAND_ROOTS_GLSL
#define SAND_ROOTS_GLSL

#include "sim_images.glsl"
#include "sim_params.glsl"
#include "sand_law.glsl"

// Sand heaped this far above the undisturbed surface (m) is still held, from the second height on it
// is loose sand lying on the roots.
const float SAND_ROOT_COVER_HELD = 0.02;
const float SAND_ROOT_COVER_LOOSE = 0.10;

// Hold of the roots at uv of the simulated square, whatever lies on them.
float sandRootPlate(vec2 uv) {
	return textureLod(uSimR32[R32_ROOTS], uv, 0.0).r;
}

// Hold of the roots on the sand at uv whose surface lies at `height`: the sand above the undisturbed
// surface (RG32_ORIGIN) by more than a few centimetres is not held.
float sandRootHold(vec2 uv, float height) {
	float plate = sandRootPlate(uv);
	if (plate <= 0.0) {
		return 0.0;
	}
	float above = height - textureLod(uSimRg32[RG32_ORIGIN], uv, 0.0).x;
	return plate * (1.0 - smoothstep(SAND_ROOT_COVER_HELD, SAND_ROOT_COVER_LOOSE, above));
}

// Share of a cut that the ground at world xz lets a tool take: nothing where the roots hold.
float sandRootGive(vec2 xz, float height) {
	return 1.0 - sandRootHold(xz / uSimParams.sand.a.x + 0.5, height);
}

// Sand held by roots stands like a wall: from half the hold on it does not slide at all, below it
// stands steeper and slides slower; standing water at its foot does not undermine it.
SandStrength sandRootStrength(SandStrength s, float hold) {
	if (hold <= 0.0) {
		return s;
	}
	if (hold >= 0.5) {
		s.crit = SAND_RIGID;
	} else {
		s.crit = mix(sandFirm(s.crit), SAND_STEEP, smoothstep(0.0, 0.5, hold));
	}
	s.rate *= 1.0 - 0.8 * hold;
	s.soft *= 1.0 - hold;
	return s;
}

// Share of the sand that running water carries away from a cell the roots hold.
float sandRootErodibility(float hold) {
	return mix(1.0, 0.05, hold);
}

#endif
