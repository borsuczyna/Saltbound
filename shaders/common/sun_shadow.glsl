// Sun shadow of objects that the heightfield cannot see: palms, shrubs, grass, litter and bodies.
// Contract between the flora port (which owns the shadow map, bindings 180-189) and every
// shader that lights something outdoors (sand, soil, litter, rocks, water). The flora port
// replaces the body of this function; its signature stays. Until then nothing casts.
#ifndef SUN_SHADOW_GLSL
#define SUN_SHADOW_GLSL

#include "bindings.glsl"

// Fraction of the sun that reaches `worldPos` past the shadow casters, 0..1. `normal` is the
// surface normal used for the slope bias.
float sunShadowVisibility(vec3 worldPos, vec3 normal) {
	return 1.0;
}

#endif
