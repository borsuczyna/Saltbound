// How every low plant stands on the live ground (binding 188), kept by flora_ground.comp: rooted
// grass, shrubs and young palms settle with the sand when it is lowered a little under them; dug out
// (the sand under the foot or round the roots taken away) they are uprooted, drop onto what is left
// and topple over about their foot until they lie on the ground. Mature palms keep their planted foot
// (digging under trunks is blocked by the sand tools).
//
// Shrubs and tussocks near the camera do not topple whole: dug out, they fall apart into pieces that
// the CPU makes bodies of (flora_broken.glsl), and the instance is no longer drawn.
//
// Entry per instance: pivot = (where the foot is now, state), topple = (direction it falls towards
// (xz, unit), angle from the vertical, angular rate), motion = (vertical velocity, seconds since it
// was uprooted, unused, unused). State 0: not seen yet (the planted foot), 1 rooted, 2 uprooted,
// 3 fallen apart (hidden).
#ifndef FLORA_GROUND_GLSL
#define FLORA_GROUND_GLSL

#include "flora_common.glsl"

#define FLORA_GROUND_UNSEEN 0.0
#define FLORA_GROUND_ROOTED 1.0
#define FLORA_GROUND_UPROOTED 2.0
#define FLORA_GROUND_BROKEN 3.0

struct FloraGround {
	vec4 pivot;
	vec4 topple;
	vec4 motion;
};

#ifdef FLORA_GROUND_WRITER
layout(std430, set=0, binding=188) buffer FloraGroundBuffer {
#else
layout(std430, set=0, binding=188) readonly buffer FloraGroundBuffer {
#endif
	FloraGround floraGround[];
};

// Did the instance fall apart into pieces (it is not drawn any more)?
bool floraGroundBroken(uint index) {
	return floraGround[index].pivot.w > FLORA_GROUND_BROKEN - 0.5;
}

// Where an instance stands now and how it is tipped over.
struct FloraPose {
	vec3 pivot;            // the foot
	vec4 tilt;             // rotation about the foot (unit quaternion), identity while rooted
	float rooted;          // 1 rooted, 0 lying uprooted (no sway, no bend)
};

// Rotation that turns the vertical towards `direction` (xz) by `angle`.
vec4 floraToppleQuat(vec2 direction, float angle) {
	vec3 axis = vec3(direction.y, 0.0, -direction.x);
	return vec4(axis * sin(0.5 * angle), cos(0.5 * angle));
}

FloraPose floraGroundPose(uint index, FloraInstance instance) {
	FloraGround ground = floraGround[index];
	FloraPose pose;
	pose.pivot = instance.positionScale.xyz;
	pose.tilt = vec4(0.0, 0.0, 0.0, 1.0);
	pose.rooted = 1.0;
	if (ground.pivot.w > FLORA_GROUND_UNSEEN + 0.5) {
		pose.pivot = ground.pivot.xyz;
	}
	if (ground.pivot.w > FLORA_GROUND_ROOTED + 0.5) {
		pose.tilt = floraToppleQuat(ground.topple.xy, ground.topple.z);
		pose.rooted = 0.0;
	}
	return pose;
}

// A point placed relative to the planted foot `foot`, moved with the plant to where it stands now.
vec3 floraPosePoint(FloraPose pose, vec3 foot, vec3 point) {
	return pose.pivot + floraRotate(pose.tilt, point - foot);
}

#endif
