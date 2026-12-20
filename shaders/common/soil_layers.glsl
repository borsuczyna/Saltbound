// The layers of the soil tracer (ground_soil.glsl): the surface layer whose composition the tracer
// describes, what lies under it, and how sand or soil laid on it mixes in. Shared by the sand law
// (soil_law.glsl) and every pass that takes sand from the ground or lays it down (the tools of the
// main grid, the transit around bodies, held sand and grains: sand_deposit.glsl).
//
// Mixing is by mass: material arriving on a cell mixes with the surface layer in proportion to the
// metres of each, so a share is carried along with the sand it belongs to.
//
// Requires ground_soil.glsl.
#ifndef SOIL_LAYERS_GLSL
#define SOIL_LAYERS_GLSL

// Thickness of the surface layer whose composition the tracer describes, m. Sand that arrives mixes
// into it, sand that leaves lays open the layer below (soilUnder).
const float SOIL_LAYER = 0.02;

// Soil share of the layer that lies `dug` metres below the undisturbed surface at uv: the soil of the
// ground map down to its depth, sand below.
float soilBelow(vec2 uv, float dug) {
	vec4 g = textureLod(uGroundMap, uv, 0.0);
	float depth = max(g.g * GROUND_SOIL_DEPTH_RANGE, 0.01);
	return g.r * (1.0 - smoothstep(0.7 * depth, depth, dug));
}

// Soil share of the layer laid open `dug` metres below the undisturbed surface at uv, under a surface
// layer that holds `own`. Above the undisturbed surface lies a heap of what was put there, which is
// taken to be what its surface shows (a heap of dug soil stays soil as it is dug or washed away);
// below it the ground of the ground map (soilBelow).
float soilUnder(vec2 uv, float dug, float own) {
	return dug <= 0.0 ? own : soilBelow(uv, dug);
}

// Soil share of the sand `below` metres under a surface at height `top` whose surface layer holds
// `own`: the surface layer itself, then what lies under it (soilUnder).
float soilAtDepth(vec2 uv, float own, float top, float below) {
	if (below < SOIL_LAYER) {
		return own;
	}
	float origin = textureLod(uSimRg32[RG32_ORIGIN], uv, 0.0).x;
	return soilUnder(uv, origin - (top - below), own);
}

// Soil share of a column `cut` metres deep taken from the top of a surface at height `top` whose
// surface layer holds `own`: the surface layer, then the layer at the bottom of the cut.
float soilOfCut(vec2 uv, float own, float top, float cut) {
	if (cut <= SOIL_LAYER) {
		return own;
	}
	float deep = soilAtDepth(uv, own, top, cut);
	return (SOIL_LAYER * own + (cut - SOIL_LAYER) * deep) / cut;
}

// Composition of the surface layer after `gain` metres arrive from the neighbours with soil shares
// `their` (one per side). Exactly `own` when nothing arrives. The arrivals and the old surface layer
// mix by their mass: what was just laid down dominates as soon as it is thicker than the layer.
float soilMix(float own, vec4 gain, vec4 their) {
	float total = dot(gain, vec4(1.0));
	if (total <= 0.0) {
		return own;
	}
	return (own * SOIL_LAYER + dot(gain, their)) / (SOIL_LAYER + total);
}

// Composition of the surface layer after `gain` metres with the soil share `their` were laid on it
// (sand or soil from the hands, grains, transit).
float soilLaid(float own, float gain, float their) {
	return soilMix(own, vec4(max(gain, 0.0), 0.0, 0.0, 0.0), vec4(clamp(their, 0.0, 1.0), 0.0, 0.0, 0.0));
}

#endif
