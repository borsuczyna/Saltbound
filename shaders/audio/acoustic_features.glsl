// Per-cell acoustic features of the shallow-water state (see docs/audio.md, "GPU analysis").
//
// Every feature is an intensive source strength (per square metre of water surface) of one
// physical sound-producing process. They are read-only views of the water solver outputs:
//   iW     r = depth (m), g/b = velocity (m/s)
//   iFlux  outflow through the faces (-x, +x, -z, +z) in m^2/s, from the last sub-step
//   iFoamSrc  r = surface bubbles, g = entrained air, b = recent wash, a = breaker activity
//   iTsrc  r = sand bed height (m)
// The rate of change of the depth is rebuilt from the face fluxes (continuity), so no history
// is needed: dh/dt = (inflow - outflow) / dx.
#ifndef ACOUSTIC_FEATURES_GLSL
#define ACOUSTIC_FEATURES_GLSL

#include "sim_common.glsl"
#include "acoustic_layout.glsl"

const float WET_DEPTH = 0.002;
const float GRADIENT_WET_DEPTH = 0.02;
const float MAX_CHANNEL_SEARCH = 1.2;   // metres searched on each side for a channel bank
const int MAX_CHANNEL_STEPS = 12;
const float CHANNEL_MIN_BANK = 0.015;   // metres a bank must rise above the water surface
const float POUR_MIN_DROP = 0.025;      // a step lower than this is just a slope
const float ROCK_FOOTPRINT = 0.95;      // horizontal radius (m) of the optional shore boulder

struct AcousticFeatures {
	float values[ACOUSTIC_FEATURES];
};

struct Neighbourhood {
	float depth[4];
	float bed[4];
	vec2 velocity[4];
};

float faceInflow(ivec2 cell, int face) {
	ivec2 neighbour = cell + EDGE_OFFSETS[face];
	if (!cellInBounds(neighbour)) {
		return 0.0;
	}

	// The neighbour sends water towards us through its opposite face.
	return imageLoad(iFlux, neighbour)[face ^ 1];
}

float depthRate(ivec2 cell, vec4 ownOutflow) {
	float inflow = 0.0;
	for (int face = 0; face < 4; ++face) {
		inflow += faceInflow(cell, face);
	}

	float outflow = ownOutflow.x + ownOutflow.y + ownOutflow.z + ownOutflow.w;
	return (inflow - outflow) / cellSize();
}

Neighbourhood loadNeighbourhood(ivec2 cell) {
	Neighbourhood around;
	for (int face = 0; face < 4; ++face) {
		ivec2 neighbour = cell + EDGE_OFFSETS[face];
		vec4 water = loadW(neighbour);
		around.depth[face] = water.r;
		around.velocity[face] = water.gb;
		around.bed[face] = loadT(neighbour).r;
	}

	return around;
}

// Central differences of a quantity stored per face (-x, +x, -z, +z).
vec2 faceGradient(float minusX, float plusX, float minusZ, float plusZ) {
	return vec2(plusX - minusX, plusZ - minusZ) / (2.0 * cellSize());
}

// Distance (m) to the first bank along `direction`, or a negative value if none is found.
// A bank is sand rising above `bankHeight`: a real wall of a trench or rivulet. A merely dry cell
// does not count, otherwise every swash sheet on the flat beach (dry patches beside the flow)
// would be heard as a running stream.
float bankDistance(ivec2 cell, vec2 direction, float bankHeight, int steps) {
	vec2 start = vec2(cell) + 0.5;
	for (int step = 1; step <= steps; ++step) {
		ivec2 probe = ivec2(floor(start + direction * float(step)));
		if (!cellInBounds(probe)) {
			return -1.0;
		}

		float probeBed = imageLoad(iTsrc, probe).r;
		if (probeBed > bankHeight) {
			return float(step) * cellSize();
		}
	}

	return -1.0;
}

// Width (m) of the wet channel across the flow, or a negative value if it is not confined.
float channelWidth(ivec2 cell, vec2 flowDirection, float bed, float depth) {
	// Both walls must reach above the water surface: the flow is really confined between them.
	float bankHeight = bed + depth + CHANNEL_MIN_BANK;
	int steps = min(MAX_CHANNEL_STEPS, int(ceil(MAX_CHANNEL_SEARCH / cellSize())));
	vec2 across = vec2(-flowDirection.y, flowDirection.x);
	float left = bankDistance(cell, across, bankHeight, steps);
	float right = bankDistance(cell, -across, bankHeight, steps);
	if (left < 0.0 || right < 0.0) {
		return -1.0;
	}

	return left + right - cellSize();
}

AcousticFeatures evaluateAcousticFeatures(ivec2 cell, vec4 rock) {
	AcousticFeatures features;
	for (uint index = 0u; index < ACOUSTIC_FEATURES; ++index) {
		features.values[index] = 0.0;
	}

	vec4 water = imageLoad(iW, cell);
	vec4 foam = imageLoad(iFoamSrc, cell);
	float depth = water.r;
	float bed = imageLoad(iTsrc, cell).r;

	// Freshly drained sand keeps fizzing for a moment after the water has gone. The wash memory
	// is 1 while flooded and decays at 0.45 / s afterwards: the fizz window is ~0.1 s to 2 s.
	float nearlyDry = 1.0 - smoothstep(WET_DEPTH, 0.015, depth);
	float drained = smoothstep(0.35, 0.6, foam.b) * (1.0 - smoothstep(0.93, 0.985, foam.b));
	features.values[FEATURE_FIZZ] = nearlyDry * drained;
	if (depth < WET_DEPTH) {
		return features;
	}

	vec2 velocity = water.gb;
	float speed = length(velocity);
	vec2 flowDirection = speed > 1.0e-4 ? velocity / speed : vec2(0.0);
	float surface = bed + depth;

	vec4 outflow = imageLoad(iFlux, cell);
	float rate = depthRate(cell, outflow);
	Neighbourhood around = loadNeighbourhood(cell);

	vec2 depthGradient = faceGradient(around.depth[0], around.depth[1], around.depth[2], around.depth[3]);
	vec2 bedGradient = faceGradient(around.bed[0], around.bed[1], around.bed[2], around.bed[3]);
	bool anyDryNeighbour = false;
	bool allNeighboursFlowing = depth > GRADIENT_WET_DEPTH;
	for (int face = 0; face < 4; ++face) {
		anyDryNeighbour = anyDryNeighbour || around.depth[face] < WET_DEPTH;
		allNeighboursFlowing = allNeighboursFlowing && around.depth[face] > GRADIENT_WET_DEPTH;
	}

	float thin = 1.0 - smoothstep(0.03, 0.12, depth);
	float draining = smoothstep(0.0, 0.02, -rate);
	features.values[FEATURE_WET_AREA] = 1.0;
	features.values[FEATURE_FIZZ] += thin * draining * smoothstep(0.35, 0.95, foam.b) * nearlyDry;

	// Breaking: the solver's breaker activity marks compressive fronts that entrain air.
	features.values[FEATURE_BREAKING] = foam.a * min(depth, 1.5) * (0.5 + speed);
	features.values[FEATURE_ENTRAINED_AIR] = foam.g * min(depth, 1.0);
	// Foam bubbles burst audibly where the foam is stranded in the swash; foam floating on deeper
	// water (most of the sea surface) is drowned out and must not crackle all the time.
	features.values[FEATURE_FOAM_POP] = foam.r * thin;

	// Bore: a fast front advancing into shallower water, or water rising quickly.
	float advancing = smoothstep(0.02, 0.25, dot(velocity, -depthGradient));
	float shallowFront = 1.0 - smoothstep(0.35, 0.7, depth);
	features.values[FEATURE_BORE] = shallowFront * smoothstep(0.3, 0.8, speed)
			* (advancing * depth * speed * speed + 0.3 * max(rate, 0.0) * speed);

	// Sheet flow: friction dissipation of a thin film over sand scales with speed cubed.
	features.values[FEATURE_SHEET_FLOW] = thin * speed * speed * speed;

	// Backwash: thin water draining down the beach face.
	float downhill = smoothstep(0.0, 0.08, dot(velocity, -bedGradient));
	features.values[FEATURE_BACKWASH] = thin * speed * speed * downhill * (0.3 + 0.7 * draining);

	// Turbulence: velocity gradients inside fully wetted flow (eddies behind obstacles, shear).
	if (allNeighboursFlowing) {
		vec2 velocityXGradient = faceGradient(around.velocity[0].x, around.velocity[1].x,
				around.velocity[2].x, around.velocity[3].x);
		vec2 velocityZGradient = faceGradient(around.velocity[0].y, around.velocity[1].y,
				around.velocity[2].y, around.velocity[3].y);
		float vorticity = abs(velocityZGradient.x - velocityXGradient.y);
		float strain = length(vec2(velocityXGradient.x - velocityZGradient.y, velocityXGradient.y + velocityZGradient.x));
		float gradientNorm = min(vorticity + strain, 20.0);
		features.values[FEATURE_TURBULENCE] = min(depth, 0.6) * speed * gradientNorm * smoothstep(0.4, 1.0, speed);
	}

	// Channel: fast, shallow flow with banks close on both sides (a dug trench or a rivulet).
	if (speed > 0.12 && depth < 0.35) {
		float width = channelWidth(cell, flowDirection, bed, depth);
		if (width > 0.0) {
			float confinement = 1.0 - smoothstep(0.3, 1.0, width);
			float channel = confinement * depth * speed * speed;
			features.values[FEATURE_CHANNEL] = channel;
			features.values[FEATURE_CHANNEL_SPEED] = channel * speed;
			features.values[FEATURE_CHANNEL_DEPTH] = channel * depth;
		}
	}

	// Pour: discharge over a step whose foot lies below this cell's bed (free fall).
	for (int face = 0; face < 4; ++face) {
		float drop = bed - (around.bed[face] + around.depth[face]);
		if (drop > POUR_MIN_DROP && outflow[face] > 1.0e-5) {
			float power = outflow[face] * GRAV * min(drop, 2.0) / cellSize();
			features.values[FEATURE_POUR] += power;
			features.values[FEATURE_POUR_DROP] += power * min(drop, 2.0);
		}
	}

	// Lapping: the waterline itself (a dry neighbour) rising and falling slowly.
	float calm = 1.0 - smoothstep(0.2, 0.6, speed);
	features.values[FEATURE_LAPPING] = anyDryNeighbour ? abs(rate) * calm : 0.0;

	// Impact: flow driven against a wall of sand ahead, or surging around the shore boulder.
	ivec2 aheadOffset = abs(flowDirection.x) > abs(flowDirection.y)
			? ivec2(sign(flowDirection.x), 0) : ivec2(0, sign(flowDirection.y));
	if (speed > 0.2) {
		float aheadBed = loadT(cell + aheadOffset).r;
		float wall = smoothstep(0.0, 0.1, aheadBed - surface);
		features.values[FEATURE_IMPACT] = wall * depth * speed * speed;
	}
	if (rock.w > 0.5) {
		vec2 toRock = rock.xz - cellToWorld(cell);
		float distanceToRock = length(toRock);
		float contact = 1.0 - smoothstep(0.75 * ROCK_FOOTPRINT, 1.35 * ROCK_FOOTPRINT, distanceToRock);
		float approach = max(dot(velocity, toRock / max(distanceToRock, 1.0e-3)), 0.0);
		features.values[FEATURE_IMPACT] += contact * (depth * approach * approach
				+ 0.5 * abs(rate) * min(depth, 0.5) + 0.3 * depth * speed * speed);
	}

	return features;
}

#endif
