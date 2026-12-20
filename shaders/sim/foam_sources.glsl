// Foam source terms for foam.comp: air entrained by breaking crests and colliding currents, and the
// compression of surface foam where the depth-averaged flow converges.
// Include after sim_common.glsl.
#ifndef FOAM_SOURCES_GLSL
#define FOAM_SOURCES_GLSL

const float BREAKING_AIR_RATE = 9.0;            // 1/s of entrainment at full breaking intensity (W.a = 1)
const float FOAM_COMPRESSION_GAIN = 0.7;        // growth per unit of flow convergence (1/s)
const float MAX_COMPRESSION = 2.0;              // 1/s: bounds the growth rate at stagnation points

// Dissipation proxy at a compressive front. The cubic velocity jump divided
// by distance scales as specific power (m^2/s^3). A steep free surface or
// opposed currents must coincide with compression. Neither depth nor uniform
// translation can create air. Ignore dry samples: terrain is not a wave.
float breakerPower(float u, float v, float elevationJump, float dx) {
	float closing = max(u - v, 0.0);
	float compression = smoothstep(0.65, 2.8, closing / dx);
	float steep = smoothstep(0.07, 0.32, abs(elevationJump) / dx);
	float impact = smoothstep(0.04, 0.38, min(u, -v));
	return compression * max(steep, impact) * closing * closing * closing / dx;
}

// Convergence -div(u) (1/s) of the cell-centred flow, zero where the flow spreads out or the cell is dry.
float flowCompression(ivec2 cell) {
	vec4 east = loadW(cell + ivec2(1, 0));
	vec4 west = loadW(cell - ivec2(1, 0));
	vec4 north = loadW(cell + ivec2(0, 1));
	vec4 south = loadW(cell - ivec2(0, 1));
	if (min(min(east.r, west.r), min(north.r, south.r)) < 0.01) {
		return 0.0;
	}

	float divergence = (east.g - west.g + north.b - south.b) / (2.0 * cellSize());
	return clamp(-divergence, 0.0, MAX_COMPRESSION);
}

#endif
