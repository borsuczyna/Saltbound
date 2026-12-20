// Spilling breakers in the shallow-water solver, after the eddy-viscosity model of Kennedy et al. (2000).
//
// water_update.comp detects breaking from the rate of rise of the free surface relative to the shallow-water
// wave speed and stores the breaking intensity (0..1) in W.a. water_flux.comp turns it into an eddy viscosity
// on the face velocities: the front stays steep but cannot over-steepen into a grid-scale spike, and the
// wave loses energy the way a spilling breaker does. foam.comp injects air from the same mask and the water
// shader drapes crest foam down the faces it marks.
//
// Stability: the viscosity is capped at a fixed explicit diffusion number, and the intensity is recomputed
// every substep from the local state (a short memory only), so no history can run away.
// Include after sim_common.glsl and water_advection.glsl.
#ifndef WATER_BREAKING_GLSL
#define WATER_BREAKING_GLSL

const float BREAKING_ONSET_RATIO = 0.35;        // d(eta)/dt / sqrt(g h) at full breaking
const float BREAKING_STOP_RATIO = 0.15;         // below this the crest stops breaking
const float BREAKING_MEMORY = 0.25;             // s: a breaking crest keeps breaking while it still rises
const float BREAKING_MIN_DEPTH = 0.06;          // m: thin swash is a bore edge, not a breaker
const float BREAKING_FULL_DEPTH = 0.2;
const float BREAKING_MIXING_LENGTH = 1.2;       // delta_b: eddy size in units of the depth
const float BREAKING_RISE_SCALE = 0.35;         // typical d(eta)/dt of a breaking face, in units of sqrt(g h)
const float BREAKING_MAX_DIFFUSION = 0.08;      // nu dt / dx^2 per pipe (both pipes of a face respond): explicit limit with margin

// Breaking intensity of one cell from the surface rise rate (m/s) over the last substep.
float breakingIntensity(float surfaceRiseRate, float depth, float previousIntensity, float dt) {
	if (depth <= BREAKING_MIN_DEPTH || isnan(surfaceRiseRate)) {
		return 0.0;
	}

	float riseRatio = surfaceRiseRate / sqrt(GRAV * depth);
	float onset = smoothstep(BREAKING_STOP_RATIO, BREAKING_ONSET_RATIO, riseRatio);
	float stillRising = step(0.5 * BREAKING_STOP_RATIO, riseRatio);
	float persisting = clamp(previousIntensity, 0.0, 1.0) * exp(-dt / BREAKING_MEMORY) * stillRising;
	float depthWindow = smoothstep(BREAKING_MIN_DEPTH, BREAKING_FULL_DEPTH, depth);

	return clamp(max(onset, persisting) * depthWindow, 0.0, 1.0);
}

// Eddy viscosity (m^2/s) on a face whose two cells have the given breaking intensities.
float breakingEddyViscosity(float intensity, float faceDepth, float dt) {
	float riseRate = BREAKING_RISE_SCALE * sqrt(GRAV * faceDepth);
	float viscosity = intensity * BREAKING_MIXING_LENGTH * BREAKING_MIXING_LENGTH * faceDepth * riseRate;
	float stableLimit = BREAKING_MAX_DIFFUSION * cellSize() * cellSize() / max(dt, 1.0e-5);
	return min(viscosity, stableLimit);
}

// Laplacian (1/(m s)) of the face-normal velocity at the face between `cell` and `cell + axisCell`, from the
// cell-centred velocities in W: the face values are averages of the two adjacent cells.
float faceVelocityLaplacian(ivec2 cell, ivec2 axisCell) {
	vec2 axis = vec2(axisCell);
	ivec2 sideCell = ivec2(axisCell.y, axisCell.x);

	float behind = cellVelocityAlong(cell - axisCell, axis);
	float own = cellVelocityAlong(cell, axis);
	float next = cellVelocityAlong(cell + axisCell, axis);
	float ahead = cellVelocityAlong(cell + 2 * axisCell, axis);
	float alongAxis = 0.5 * (behind + ahead - own - next);

	float face = 0.5 * (own + next);
	float sidePlus = faceVelocityAlong(cell + sideCell, axisCell, axis);
	float sideMinus = faceVelocityAlong(cell - sideCell, axisCell, axis);
	float acrossAxis = sidePlus + sideMinus - 2.0 * face;

	float inverseCell = 1.0 / cellSize();
	return (alongAxis + acrossAxis) * inverseCell * inverseCell;
}

// Discharge change (m^2/s) of one face over dt from breaking turbulence.
float breakingFaceDischarge(ivec2 cell, ivec2 axisCell, float breakingCell, float breakingNeighbour,
		float faceDepth, float dt) {
	float intensity = max(breakingCell, breakingNeighbour);
	if (intensity <= 0.0 || faceDepth <= BREAKING_MIN_DEPTH) {
		return 0.0;
	}

	float viscosity = breakingEddyViscosity(intensity, faceDepth, dt);
	float velocityChange = dt * viscosity * faceVelocityLaplacian(cell, axisCell);
	velocityChange = clamp(velocityChange, -ADVECTION_MAX_DELTA_SPEED, ADVECTION_MAX_DELTA_SPEED);
	return faceDepth * velocityChange;
}

#endif
