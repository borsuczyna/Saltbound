// Shoreline foam rendering, driven by the simulated foam state (foam.comp) and the solver's breaking mask.
//
// Four visually distinct components, after the reference:
//   - the bubble sheet: discrete ring bubbles at three scales over a lace network, both carried by a
//     dual-phase flow advection and the lace smeared along fast flow into comet tails;
//   - the crest drape: a saw-tooth comb of streaks hanging down the face of a breaking crest;
//   - the bore-front band: a constant-width milky roll along every advancing wet/dry front, detected from
//     the depth field (not advected), with a dark meniscus just ahead of it;
//   - the milky veil: aeration of the water column (returned as `aeration`, shaded as a volume).
// Include after water_shore.glsl.
#ifndef WATER_FOAM_GLSL
#define WATER_FOAM_GLSL

#include "water_shore.glsl"

struct WaterFoam {
	float coverage;         // opaque surface foam 0..1
	float aeration;         // milky veil in the water column 0..1
	float contactLine;      // dark meniscus along an advancing wet/dry front 0..1
};

const float FOAM_ADVECTION_CYCLE = 1.2;         // s: period of each flow-advection phase
const float FOAM_MAX_ADVECTION_SPEED = 1.5;     // m/s: bounds the per-phase travel
const float FOAM_UNRESOLVED_FOOTPRINT = 0.03;   // m per pixel where the sheet turns into its average
const float DRAPE_COLUMN_WIDTH = 0.055;         // m: comb tooth spacing along the crest
const float BAND_WIDTH = 0.3;                   // m: width of the bore-front roll
const float CONTACT_LINE_WIDTH = 0.035;         // m

// ---- Bubble sheet --------------------------------------------------------------------------

// Ring bubbles on one grid scale: bright rim, clear core. Cells are populated with probability `density`,
// so a thinning sheet loses bubbles one by one. Unresolved bubbles turn into their mean coverage.
float foamBubbleLayer(vec2 p, float cellSize, float density, float footprint, float seed) {
	vec2 grid = p / cellSize + seed;
	vec2 id = floor(grid);
	vec2 local = fract(grid) - 0.5;
	float pixel = footprint / cellSize;

	float present = step(waterHash(id + seed), density);
	vec2 jitter = vec2(waterHash(id + 7.3), waterHash(id + 3.1)) - 0.5;
	float radius = 0.2 + 0.13 * waterHash(id - 9.2);
	float centreDistance = length(local - jitter * 0.24);
	float rimHalfWidth = 0.05 + 0.5 * pixel;
	float rim = 1.0 - smoothstep(rimHalfWidth, rimHalfWidth + 0.02 + pixel, abs(centreDistance - radius));

	float resolved = 1.0 - smoothstep(0.25, 0.7, pixel);
	float meanCoverage = density * 0.16;
	return mix(meanCoverage, present * rim, resolved);
}

// Bubbles of ~0.4, ~1 and ~2 cm; small ones are the most numerous.
float foamBubbles(vec2 p, float density, float footprint) {
	float small = foamBubbleLayer(p, 0.011, density, footprint, 0.0);
	float medium = foamBubbleLayer(p, 0.026, 0.75 * density, footprint, 17.0);
	float large = foamBubbleLayer(p, 0.055, 0.45 * density, footprint, 41.0);
	return 1.0 - (1.0 - small) * (1.0 - medium) * (1.0 - large);
}

// Lace: thin connected threads around cells of ~0.1 - 0.3 m (iso-lines of warped value noise).
float foamLaceThreads(vec2 p, float footprint) {
	float warp = waterValueNoise(p * 2.3 + 3.7);
	float cells = waterValueNoise(p * 6.5 + warp * 1.8);
	float fine = waterValueNoise(p * 16.0 + cells * 1.4);
	float threadWidth = 0.05 + 2.0 * footprint;
	float coarseThreads = 1.0 - smoothstep(threadWidth, threadWidth + 0.04, abs(cells - 0.5));
	float fineThreads = 1.0 - smoothstep(threadWidth, threadWidth + 0.04, abs(fine - 0.5));
	float resolved = 1.0 - smoothstep(0.008, 0.025, footprint);
	return mix(0.22, max(coarseThreads, 0.7 * fineThreads), resolved);
}

// Lace smeared along the flow: the maximum of three taps along the flow direction turns cells into
// elongated streaks (up to ~3x) where the current is fast, e.g. the wakes behind obstacles.
float foamStretchedLace(vec2 p, vec2 flowDirection, float stretchLength, float footprint) {
	float lace = foamLaceThreads(p, footprint);
	if (stretchLength <= 0.005) {
		return lace;
	}

	lace = max(lace, foamLaceThreads(p - flowDirection * (0.5 * stretchLength), footprint));
	return max(lace, foamLaceThreads(p - flowDirection * stretchLength, footprint));
}

float foamSheet(vec2 p, float amount, vec2 flowDirection, float stretchLength, float footprint) {
	float patches = waterValueNoise(p * 1.6 + 7.0);
	float density = clamp(amount * (0.55 + 0.9 * patches), 0.0, 1.0);

	float lace = foamStretchedLace(p, flowDirection, stretchLength, footprint);
	float laceCoverage = lace * smoothstep(0.04, 0.35, amount) * (0.55 + 0.45 * amount);
	float bubbles = foamBubbles(p, density, footprint);
	// Fresh whitewater is a continuous sheet.
	float solid = smoothstep(0.62, 0.95, amount + 0.25 * (patches - 0.5));

	return max(max(laceCoverage, bubbles), solid);
}

// Two overlapping short backtraces in world space keep the pattern moving with the flow without
// stretching it without bound; the returning phase has zero weight.
float foamSheetAdvected(vec2 xz, float amount, vec2 velocity, float footprint) {
	float speed = length(velocity);
	vec2 flowDirection = speed > 1.0e-3 ? velocity / speed : vec2(1.0, 0.0);
	vec2 travelVelocity = flowDirection * min(speed, FOAM_MAX_ADVECTION_SPEED);
	float stretchLength = clamp((speed - 0.5) * 0.1, 0.0, 0.12);

	vec2 phases = fract(G.camPos.w / FOAM_ADVECTION_CYCLE + vec2(0.0, 0.5));
	vec2 travel = travelVelocity * FOAM_ADVECTION_CYCLE;
	float sheetA = foamSheet(xz - travel * (phases.x - 0.5), amount, flowDirection, stretchLength, footprint);
	float sheetB = foamSheet(xz - travel * (phases.y - 0.5) + vec2(12.7, 5.2), amount, flowDirection, stretchLength,
			footprint);
	return mix(sheetA, sheetB, abs(2.0 * phases.x - 1.0));
}

// ---- Crest drape ---------------------------------------------------------------------------

// Comb of streaks hanging from a breaking crest down its front face. Each tooth reaches a random
// fraction of the face height; the teeth run across the crest along the local swell direction.
float foamCrestDrape(vec2 xz, vec2 uv, vec2 velocity, float footprint) {
	vec2 slope = shoreSimSlope(uv);
	float steepness = length(slope);
	if (steepness < 0.12) {
		return 0.0;
	}

	vec2 upFace = slope / steepness;
	// Only the front face: the water under a crest runs down it.
	float frontFace = smoothstep(-0.05, 0.25, -dot(velocity, upFace));
	if (frontFace <= 0.0) {
		return 0.0;
	}

	float uvPerMetre = 1.0 / G.sim.x;
	float here = waterSimSurface(uv);
	float crest = here;
	float breaking = 0.0;
	const float probes[4] = float[4](0.0, 0.2, 0.45, 0.8);
	for (int probe = 0; probe < 4; ++probe) {
		vec2 probeUV = uv + upFace * (probes[probe] * uvPerMetre);
		breaking = max(breaking, max(simFlow(probeUV).z, simSurfSlope(probeUV).z));
		crest = max(crest, waterSimSurface(probeUV));
	}
	if (breaking < 0.02) {
		return 0.0;
	}

	float trough = waterSimSurface(uv - upFace * (0.5 * uvPerMetre));
	float belowCrest = clamp((crest - here) / max(crest - trough, 1.0e-3), 0.0, 1.0);

	vec2 crestAxis = uSimParams.swell[SWELL_DRAWN].heading.xy;
	float across = dot(xz - G.camPos.xz, vec2(-crestAxis.y, crestAxis.x)) / DRAPE_COLUMN_WIDTH;
	float reach = mix(0.25, 0.95, waterHash(vec2(floor(across), 3.7)));
	float hanging = 1.0 - smoothstep(reach - 0.15, reach, belowCrest);
	float tooth = 1.0 - abs(fract(across) - 0.5) * 2.0;
	float pixelColumns = footprint / DRAPE_COLUMN_WIDTH;
	float toothMask = mix(smoothstep(0.2, 0.65, tooth), 0.55, smoothstep(0.3, 1.0, pixelColumns));

	return clamp(breaking * 1.4, 0.0, 1.0) * hanging * toothMask * frontFace * smoothstep(0.12, 0.3, steepness);
}

// ---- Bore-front band -----------------------------------------------------------------------

// Milky roll of constant width along an advancing wet/dry front, from the depth field: the distance to
// the contact line is depth / |grad depth| and the front advances where the flow points to the dry side.
float foamBoreFrontBand(vec2 uv, float depth, vec2 velocity, out float contactLine) {
	contactLine = 0.0;
	if (depth > 0.3) {
		return 0.0;
	}

	float uvStep = waterDx() / G.sim.x;
	vec2 depthGradient = vec2(
		waterSimDepth(uv + vec2(uvStep, 0.0)) - waterSimDepth(uv - vec2(uvStep, 0.0)),
		waterSimDepth(uv + vec2(0.0, uvStep)) - waterSimDepth(uv - vec2(0.0, uvStep))
	) / (2.0 * waterDx());
	float gradientLength = length(depthGradient);
	if (gradientLength < 0.03) {
		return 0.0;
	}

	vec2 towardDry = -depthGradient / gradientLength;
	float advancing = smoothstep(0.08, 0.4, dot(velocity, towardDry));
	float edgeDistance = depth / gradientLength;

	contactLine = (1.0 - smoothstep(0.4 * CONTACT_LINE_WIDTH, CONTACT_LINE_WIDTH, edgeDistance)) * max(advancing, 0.3);
	return (1.0 - smoothstep(0.55 * BAND_WIDTH, BAND_WIDTH, edgeDistance)) * advancing;
}

// ---- Combined ------------------------------------------------------------------------------

WaterFoam waterFoamLayers(vec2 xz, vec2 uv, float simWeight, float depth, float footprint) {
	WaterFoam foam;
	foam.coverage = waterFoamCoverage(xz, uv, 0.0);
	foam.aeration = 0.0;
	foam.contactLine = 0.0;
	if (simWeight <= 0.0) {
		return foam;
	}

	vec4 state = simFoam(uv);
	vec4 flow = simFlow(uv);
	vec2 velocity = flow.xy;
	float amount = state.x;

	float sheet = 0.0;
	if (amount >= 0.01) {
		sheet = foamSheetAdvected(xz, amount, velocity, footprint);
		sheet *= smoothstep(0.01, 0.12, amount);
		sheet = mix(sheet, 0.75 * amount, smoothstep(FOAM_UNRESOLVED_FOOTPRINT, 0.2, footprint));
	}

	float drape = foamCrestDrape(xz, uv, velocity, footprint);

	float contactLine;
	float band = foamBoreFrontBand(uv, depth, velocity, contactLine);
	if (band > 0.0) {
		float sparkle = foamBubbles(xz - velocity * 0.05, 0.55, footprint);
		band *= 0.8 + 0.2 * sparkle;
	}

	float coverage = max(max(sheet, drape), band);
	foam.coverage = mix(foam.coverage, coverage, simWeight);
	foam.aeration = max(state.y, 0.6 * max(flow.z, simSurfSlope(uv).z)) * simWeight;
	foam.contactLine = contactLine * simWeight;
	return foam;
}

#endif
