// Equations of motion of one sand particle for one sub-step: ballistic flight with air / water
// drag and buoyancy, impacts on the rock and the sand, and sliding as part of the shallow
// granular layer (gravity along the surface, layer pressure, rivulet channels on the rock,
// Coulomb friction with static sticking). State transitions are decided by the caller
// (sand_particle_simulate.comp) from the returned support and rest time.
// Requires: sand_particle_surface.glsl, sand_particle_layer.glsl, sim_common.glsl.
#ifndef SAND_PARTICLE_MOTION_GLSL
#define SAND_PARTICLE_MOTION_GLSL

const float GRAVITY = 9.81;
const float AIR_DRAG = 0.35;                  // 1/s, a coherent mass of sand barely slows down
const float WATER_DRAG = 9.0;                 // 1/s towards the local water velocity
const float SAND_DENSITY_RATIO = 2.65;        // quartz / water
const float MIN_WATER_DEPTH_FOR_DRAG = 0.004; // m
const float MAX_SPEED = 20.0;                 // m/s
const float LAYER_PRESSURE = 1.0;             // earth pressure coefficient of the layer
// No sand surface is steeper than this: caps the dam-break push at the rim of a landed clump.
const float MAX_LAYER_SLOPE = 1.5;
const float SAND_SPLASH = 0.08;               // share of the impact speed turned into spreading on sand
const float ROCK_SPLASH = 0.6;                // ... on hard rock
const float ROCK_FRICTION_SMOOTH = 0.3;       // Coulomb friction of sand on polished rock patches
const float ROCK_FRICTION_ROUGH = 0.55;       // ... on rough patches (they keep a residue)
const float LAYER_VISCOSITY = 1.5;            // 1/s internal damping of the sliding layer
const float DETACH_NORMAL_Y = 0.3;            // sand falls off rock flanks steeper than ~72 degrees
const float LOOSE_GRIP_START = 0.3;           // s sliding before loose sand on rock starts to creep
const float LOOSE_GRIP_FADE = 0.6;            // s over which its friction fades to a quarter
// Right after the impact the mass on the rock is dilated and agitated (collisional regime) and
// slides almost freely: this is what flattens a landed clump into a sheet within a frame or two.
const float IMPACT_FLUIDIZED_TIME = 0.12;     // s until the full Coulomb friction is back
const float IMPACT_FLUIDIZED_FRICTION = 0.3;  // friction share right after the impact

const int SUPPORT_NONE = 0;
const int SUPPORT_ROCK = 1;
const int SUPPORT_SAND = 2;

struct ParticleMotion {
	vec3 position;
	vec3 velocity;
	float moisture;
	float layerFraction; // where in the layer the particle sits (0 = on the surface, 1 = on top)
	float stateTime;     // s spent in the current state
	float restTime;      // s spent below the rest speed
	float randomAngle;   // per particle per frame, for the splash direction
	int support;         // what the particle touched or slides on this sub-step
	vec3 supportNormal;
};

vec3 tangentProject(vec3 vector, vec3 normal) {
	return vector - dot(vector, normal) * normal;
}

// 1 when the point is under standing water; also returns the water velocity there.
float waterSubmersion(vec3 position, out vec3 fluidVelocity) {
	vec2 uv = worldToUv(position.xz);
	vec4 water = textureLod(uW, uv, 0.0);
	float bed = textureLod(uT, uv, 0.0).r;
	fluidVelocity = vec3(water.g, 0.0, water.b);
	if (water.r < MIN_WATER_DEPTH_FOR_DRAG) {
		return 0.0;
	}

	return position.y < bed + water.r ? 1.0 : 0.0;
}

float effectiveGravity(float submerged) {
	return GRAVITY * mix(1.0, 1.0 - 1.0 / SAND_DENSITY_RATIO, submerged);
}

// Dynamic friction of sand sliding on sand: slightly below the angle of repose of the sim.
float sandOnSandFriction(float moisture) {
	return 0.92 * reposeTangent(moisture, 0.0);
}

float sandOnRockFriction(vec3 position, float moisture, float stateTime) {
	float friction = mix(ROCK_FRICTION_ROUGH, ROCK_FRICTION_SMOOTH, rockRoughPatch(position));
	friction += 0.6 * dampCohesion(moisture);
	// Loose sand that keeps sitting on the rock (beyond the residue it can hold) creeps off.
	float creep = smoothstep(LOOSE_GRIP_START, LOOSE_GRIP_START + LOOSE_GRIP_FADE, stateTime);

	float settled = smoothstep(0.0, IMPACT_FLUIDIZED_TIME, stateTime);

	return friction * mix(1.0, 0.25, creep) * mix(IMPACT_FLUIDIZED_FRICTION, 1.0, settled);
}

// Unit tangent of the surface at a pseudo-random azimuth.
vec3 randomTangent(vec3 normal, float angle) {
	vec3 helper = abs(normal.y) < 0.95 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0);
	vec3 first = normalize(cross(helper, normal));
	vec3 second = cross(normal, first);

	return cos(angle) * first + sin(angle) * second;
}

// Impact on a surface: Coulomb impulse friction on the tangential velocity, the normal
// velocity is absorbed and partly redirected sideways (a landing mass spreads into a sheet,
// away from where the layer is already thick).
vec3 impactVelocity(vec3 velocity, vec3 normal, vec2 layerSlope, float splash, float friction, float randomAngle) {
	float normalSpeed = dot(velocity, normal);
	if (normalSpeed >= 0.0) {
		return velocity;
	}

	vec3 tangential = velocity - normalSpeed * normal;
	float tangentialSpeed = length(tangential);
	float impulse = -normalSpeed;
	tangential *= max(tangentialSpeed - friction * impulse, 0.0) / max(tangentialSpeed, 1e-5);

	vec3 downLayer = -tangentProject(vec3(layerSlope.x, 0.0, layerSlope.y), normal);
	float downLength = length(downLayer);
	vec3 spread = downLayer / max(downLength, 1e-4) * 3.0 * smoothstep(0.0, 0.05, downLength) + randomTangent(normal, randomAngle);
	float spreadLength = length(spread);
	if (spreadLength > 1e-4) {
		tangential += spread / spreadLength * splash * impulse;
	}

	return tangential;
}

// Places a particle on the rock at its height inside the layer.
void snapToRock(inout ParticleMotion motion, float layerHeight) {
	for (int iteration = 0; iteration < 2; iteration++) {
		SurfaceContact contact = rockContact(motion.position);
		motion.position += contact.normal * (layerHeight - contact.distance);
		motion.supportNormal = contact.normal;
	}
}

void snapToSand(inout ParticleMotion motion, float layerHeight) {
	motion.position.y = sandSurfaceHeight(motion.position.xz) + layerHeight;
	motion.supportNormal = sandSurfaceNormal(motion.position.xz);

	// Where the sand meets the rock, the rock wins.
	SurfaceContact rock = rockContact(motion.position);
	if (rock.distance < 0.0) {
		vec3 outward = normalize(vec3(rock.normal.x, 0.0, rock.normal.z) + 1e-5);
		motion.position += outward * (-rock.distance / max(dot(outward, rock.normal), 0.2));
	}
}

// Ballistic sub-step. Sets motion.support when the particle hits something.
void flySubstep(inout ParticleMotion motion, float dt) {
	vec3 fluidVelocity;
	float submerged = waterSubmersion(motion.position, fluidVelocity);
	float drag = mix(AIR_DRAG, WATER_DRAG, submerged);
	vec3 surroundingVelocity = fluidVelocity * submerged;
	motion.velocity.y -= effectiveGravity(submerged) * dt;
	motion.velocity = surroundingVelocity + (motion.velocity - surroundingVelocity) * exp(-drag * dt);

	vec3 next = motion.position + motion.velocity * dt;
	vec2 layer = layerThickness(next.xz);
	vec2 spreadSlope = layerSpreadGradient(next.xz);
	motion.support = SUPPORT_NONE;

	SurfaceContact rock = rockContact(next);
	float rockLayer = layer.x * max(rock.normal.y, 0.0);
	if (rock.distance < rockLayer) {
		float friction = sandOnRockFriction(next, motion.moisture, 0.0);
		motion.velocity = impactVelocity(motion.velocity, rock.normal, spreadSlope, ROCK_SPLASH, friction, motion.randomAngle);
		next += rock.normal * (rockLayer - rock.distance);
		motion.support = rock.normal.y >= DETACH_NORMAL_Y ? SUPPORT_ROCK : SUPPORT_NONE;
		motion.supportNormal = rock.normal;
	}

	float sandHeight = sandSurfaceHeight(next.xz);
	if (next.y < sandHeight + layer.x) {
		vec3 normal = sandSurfaceNormal(next.xz);
		float friction = sandOnSandFriction(motion.moisture);
		motion.velocity = impactVelocity(motion.velocity, normal, spreadSlope, SAND_SPLASH, friction, motion.randomAngle);
		next.y = sandHeight + layer.x;
		motion.support = SUPPORT_SAND;
		motion.supportNormal = normal;
	}

	motion.position = next;
}

// Sliding sub-step on the support found in the previous sub-step. Returns false when the
// particle lost contact (fell off an edge) and flies again.
bool slideSubstep(inout ParticleMotion motion, float dt) {
	SurfaceContact rock = rockContact(motion.position);
	float sandDistance = motion.position.y - sandSurfaceHeight(motion.position.xz);
	vec2 layer = layerThickness(motion.position.xz);
	float layerHeight = layer.x * motion.layerFraction;

	bool onRock = rock.distance < sandDistance;
	float distance = onRock ? rock.distance : sandDistance;
	if (distance > layer.x + 0.03 || (onRock && rock.normal.y < DETACH_NORMAL_Y)) {
		motion.support = SUPPORT_NONE;
		return false;
	}

	vec3 normal = onRock ? rock.normal : sandSurfaceNormal(motion.position.xz);
	motion.support = onRock ? SUPPORT_ROCK : SUPPORT_SAND;
	motion.supportNormal = normal;

	vec3 fluidVelocity;
	float submerged = waterSubmersion(motion.position, fluidVelocity);
	float gravity = effectiveGravity(submerged);
	vec2 layerSlope = layerGradient(motion.position.xz);
	layerSlope *= min(1.0, MAX_LAYER_SLOPE / max(length(layerSlope), 1e-6));

	vec3 acceleration = tangentProject(vec3(0.0, -gravity, 0.0), normal);
	acceleration -= gravity * LAYER_PRESSURE * tangentProject(vec3(layerSlope.x, 0.0, layerSlope.y), normal);
	if (onRock) {
		acceleration -= gravity * tangentProject(rockChannelGradient(motion.position), normal);
	}

	float friction = onRock ? sandOnRockFriction(motion.position, motion.moisture, motion.stateTime) : sandOnSandFriction(motion.moisture);
	float normalForce = gravity * max(normal.y, 0.0);

	vec3 velocity = tangentProject(motion.velocity, normal) + acceleration * dt;
	velocity = mix(tangentProject(fluidVelocity * submerged, normal), velocity, exp(-(LAYER_VISCOSITY + WATER_DRAG * 0.3 * submerged) * dt));
	float speed = length(velocity);
	float frictionLoss = friction * normalForce * dt;
	velocity *= max(speed - frictionLoss, 0.0) / max(speed, 1e-6);
	speed = length(velocity);

	motion.position += velocity * dt;
	if (onRock) {
		snapToRock(motion, layerHeight);
	} else {
		snapToSand(motion, layerHeight);
	}

	// Follow the curvature of the surface without gaining or losing speed.
	vec3 followed = tangentProject(velocity, motion.supportNormal);
	motion.velocity = followed * (speed / max(length(followed), 1e-6));

	return true;
}

#endif
