// Momentum advection for the virtual-pipe solver: the convective acceleration -(u . grad) u
// seen by one cell face, from the cell-centred velocities stored in iW (g = vx, b = vz).
// First-order upwind, so it is dissipative (stable) and lets fronts steepen into bores.
// Include after sim_common.glsl.
#ifndef WATER_ADVECTION_GLSL
#define WATER_ADVECTION_GLSL

const float ADVECTION_MIN_DEPTH = 0.015;
const float ADVECTION_MAX_DELTA_SPEED = 0.35;   // max velocity change per sub-step (m/s)

// Velocity component of a cell along `axis`.
float cellVelocityAlong(ivec2 cell, vec2 axis) {
	return dot(loadW(cell).gb, axis);
}

// Velocity along `axis` at the face between `cell` and `cell + axis`.
float faceVelocityAlong(ivec2 cell, ivec2 axisCell, vec2 axis) {
	return 0.5 * (cellVelocityAlong(cell, axis) + cellVelocityAlong(cell + axisCell, axis));
}

// Acceleration (m/s^2) along `axisCell` of the face from `cell` towards `cell + axisCell`.
float faceConvectiveAcceleration(ivec2 cell, ivec2 axisCell, float depthCell, float depthNeighbour) {
	float wetness = smoothstep(ADVECTION_MIN_DEPTH, 0.12, min(depthCell, depthNeighbour));
	if (wetness <= 0.0) {
		return 0.0;
	}

	vec2 axis = vec2(axisCell);
	ivec2 sideCell = ivec2(axisCell.y, axisCell.x);
	vec2 side = vec2(sideCell);
	float invDx = 1.0 / cellSize();

	float alongVelocity = faceVelocityAlong(cell, axisCell, axis);
	float sideVelocity = 0.5 * (dot(loadW(cell).gb, side) + dot(loadW(cell + axisCell).gb, side));

	float gradientAlong;
	if (alongVelocity > 0.0) {
		gradientAlong = (cellVelocityAlong(cell, axis) - cellVelocityAlong(cell - axisCell, axis)) * invDx;
	} else {
		gradientAlong = (cellVelocityAlong(cell + 2 * axisCell, axis) - cellVelocityAlong(cell + axisCell, axis)) * invDx;
	}

	float here = faceVelocityAlong(cell, axisCell, axis);
	float gradientSide;
	if (sideVelocity > 0.0) {
		gradientSide = (here - faceVelocityAlong(cell - sideCell, axisCell, axis)) * invDx;
	} else {
		gradientSide = (faceVelocityAlong(cell + sideCell, axisCell, axis) - here) * invDx;
	}

	return -wetness * (alongVelocity * gradientAlong + sideVelocity * gradientSide);
}

#endif
