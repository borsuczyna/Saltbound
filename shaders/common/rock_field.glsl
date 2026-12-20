// Rock field query API, shared by every system that sees rocks: rendering, path tracing, the
// heightfield GI, terrain / water / sand shadows, the shallow-water solver, foam, the sand
// particles and clumps. See docs/sand_architecture.md, section "Rocks".
//
// Representation
//   - Up to ROCK_MAX_ARCHETYPES procedural rock shapes are baked once into a signed distance atlas
//     (uRockSdf, 4 x 2 tiles of 128^3, r16f). Each tile covers the local box [-1, 1]^3; distances
//     are stored in local units.
//   - Up to ROCK_MAX_INSTANCES instances place an archetype with a rotation (unit quaternion) and a
//     uniform scale s (metres per local unit), so world distance = s * local distance.
//   - Two 64 x 64 grids of 64-bit instance masks accelerate queries (rock_grid.comp, every frame):
//     a world XZ grid over the simulation domain for point queries and a grid in the plane normal to
//     the sun for sun-shadow queries.
//   - uRockHeight (sim grid, rock_height_map.comp): r top of the rock, g underside, b the bed the
//     shallow-water solver sees (top where the rock rests on the sand, else ROCK_NO_HEIGHT), a = 1
//     where a rock covers the cell.
//   - uRockWetness: per instance an octahedral 64 x 64 map (rock-local direction from the centre)
//     of surface wetness in [0, 1], raised by water contact and drying over ~15 s (rock_wetness.comp).
//
// Public functions (all distances in metres, world space)
//   bool  rockEnabled()                                  rock field switched on
//   int   rockCount()                                    number of live instances
//   float rockDistance(vec3 p)                           signed distance to the nearest rock (lower
//                                                        bound ROCK_FAR_DISTANCE-style when no rock is near)
//   float rockDistanceNearest(vec3 p, out int index)     same, also returns the instance (-1 if none)
//   vec3  rockNormal(vec3 p)                             outward unit normal of the nearest rock
//   float rockSunVisibility(vec3 origin, vec3 dir)       soft visibility [0,1] along a ray (fast path for the sun)
//   bool  rockRayIntersect(origin, dir, maxT, out t, out normal, out index)   closest hit along a ray
//   float rockTopHeight(vec2 xz)                         top of the rock above xz or ROCK_NO_HEIGHT
//   float rockWaterBedCell(ivec2 cell, float sand)       bed height for the shallow-water solver
//   float rockWaterBedUv(vec2 uv, float sand)            same, bilinear, for the water renderer
//   float rockSimulatedBedUv(vec2 uv, float sand)        bed the solver integrates on today (see below)
//   float rockImpactPower(ivec2 cell, vec2 velocity)     foam source where flow hits a rock face
//   float rockSurfaceWetness(int index, vec3 local)      wetness of an instance's surface point
//   float rockDistanceListed(vec3 p, out int index)      exact closest rock near surfaces (contacts)
//   vec3  rockInstanceNormal(int index, vec3 p)          outward normal of one instance
//   void  rockLocalBounds(int archetype, out lo, out hi) local box around an archetype's surface
#ifndef ROCK_FIELD_GLSL
#define ROCK_FIELD_GLSL

#include "bindings.glsl"

const int ROCK_MAX_ARCHETYPES = 8;
const int ROCK_MAX_INSTANCES = 64;
const int ROCK_SDF_RESOLUTION = 128;
const ivec2 ROCK_ATLAS_TILES = ivec2(4, 2);
const vec3 ROCK_ATLAS_SIZE = vec3(512.0, 256.0, 128.0);
const int ROCK_GRID_SIZE = 64;
const float ROCK_SUN_GRID_EXTENT = 240.0;
const int ROCK_WETNESS_TILE = 64;
const int ROCK_WETNESS_TILES_PER_ROW = 8;
const float ROCK_NO_HEIGHT = -100.0;
const float ROCK_MARCH_STEP_FACTOR = 0.85;
const float ROCK_PENUMBRA_SLOPE = 0.035;
const float ROCK_PENUMBRA_MIN = 0.008;
const float ROCK_SHADOW_START = 0.012;
// Instances are listed in every grid cell their bounding sphere grown by this margin touches.
const float ROCK_GRID_MARGIN = 0.05;

// Procedural shape of one archetype, consumed by the bake (rock_shape.glsl). Local units.
struct RockArchetype {
	vec4 lobeCenters[6];   // xyz centre of an ellipsoid lobe
	vec4 lobeRadii[6];     // xyz radii
	vec4 cracks[3];        // xyz joint plane normal, w plane offset
	vec4 crackShapes[3];   // x half width, y depth, z wobble, w shoulder rounding
	vec4 pits[4];          // xyz centre, w radius (weathering pits / tafoni)
	vec4 counts;           // x lobes, y cracks, z pits, w facet planes
	vec4 form;             // x lump amplitude, y lump wavelength, z flat base height, w lobe blend radius
	vec4 facets;           // x facet inset, y facet rounding, z seed, w fine relief amplitude
};

struct RockInstance {
	vec4 centerScale;      // xyz world centre of the local box, w = scale (metres per local unit)
	vec4 rotation;         // unit quaternion, local -> world
	vec4 shape;            // x archetype, y bounding sphere radius (m), z mass (kg), w movable (0 / 1)
	vec4 material;         // x colour seed, y tint (-1 cool .. 1 warm), z lichen cover, w wetness tile
	vec4 linearVelocity;   // xyz velocity of the centre (m/s), w = seconds since the rock last moved (0 while moving)
	vec4 angularVelocity;  // xyz angular velocity (rad/s, world), w = fixed scenery boulder (1: prints nothing)
};

layout(std430, set=0, binding=120) readonly buffer RockFieldBuffer {
	uvec4 rockHeader;      // x = instance count
	RockArchetype rockArchetypes[ROCK_MAX_ARCHETYPES];
	RockInstance rockInstances[ROCK_MAX_INSTANCES];
};

#ifdef ROCK_GRID_WRITER
layout(std430, set=0, binding=121) buffer RockGridBuffer {
#else
layout(std430, set=0, binding=121) readonly buffer RockGridBuffer {
#endif
	uvec2 rockWorldCells[ROCK_GRID_SIZE * ROCK_GRID_SIZE];
	uvec2 rockSunCells[ROCK_GRID_SIZE * ROCK_GRID_SIZE];
};

// ---- Instances ---------------------------------------------------------------------------------

bool rockEnabled() {
	return G.rock.w > 0.5;
}

int rockCount() {
	return rockEnabled() ? min(int(rockHeader.x), ROCK_MAX_INSTANCES) : 0;
}

vec3 rockCenter(int index) {
	return rockInstances[index].centerScale.xyz;
}

float rockScale(int index) {
	return rockInstances[index].centerScale.w;
}

float rockRadius(int index) {
	return rockInstances[index].shape.y;
}

int rockArchetypeIndex(int index) {
	return int(rockInstances[index].shape.x + 0.5);
}

vec3 rockQuaternionRotate(vec4 quaternion, vec3 vector) {
	vec3 twice = 2.0 * cross(quaternion.xyz, vector);
	return vector + quaternion.w * twice + cross(quaternion.xyz, twice);
}

// World direction -> rock-local direction (unit length is preserved).
vec3 rockDirectionToLocal(int index, vec3 direction) {
	vec4 rotation = rockInstances[index].rotation;
	return rockQuaternionRotate(vec4(-rotation.xyz, rotation.w), direction);
}

vec3 rockDirectionToWorld(int index, vec3 direction) {
	return rockQuaternionRotate(rockInstances[index].rotation, direction);
}

// World position -> rock-local position in local units ([-1, 1]^3 is the baked box).
vec3 rockToLocal(int index, vec3 worldPos) {
	return rockDirectionToLocal(index, worldPos - rockCenter(index)) / rockScale(index);
}

vec3 rockToWorld(int index, vec3 local) {
	return rockCenter(index) + rockDirectionToWorld(index, local * rockScale(index));
}

// ---- Signed distance atlas ---------------------------------------------------------------------

// Signed distance in local units. Outside the baked box the distance to the box is added, which
// keeps the value a lower bound of the true distance.
float rockLocalDistance(int archetype, vec3 local) {
	vec3 inside = clamp(local, vec3(-1.0), vec3(1.0));
	float outside = length(local - inside);
	vec3 texel = (inside * 0.5 + 0.5) * float(ROCK_SDF_RESOLUTION - 1) + 0.5;
	texel.xy += vec2(archetype % ROCK_ATLAS_TILES.x, archetype / ROCK_ATLAS_TILES.x) * float(ROCK_SDF_RESOLUTION);

	return textureLod(uRockSdf, texel / ROCK_ATLAS_SIZE, 0.0).r + outside;
}

// Local box that contains the archetype's surface: the lobes' extents grown by the relief and
// cut at the flat base, clipped to the baked box. Used for the proxy geometry.
void rockLocalBounds(int archetype, out vec3 lower, out vec3 upper) {
	RockArchetype shape = rockArchetypes[archetype];
	lower = vec3(1.0);
	upper = vec3(-1.0);
	int lobes = int(shape.counts.x + 0.5);
	for (int lobe = 0; lobe < lobes; lobe++) {
		lower = min(lower, shape.lobeCenters[lobe].xyz - shape.lobeRadii[lobe].xyz);
		upper = max(upper, shape.lobeCenters[lobe].xyz + shape.lobeRadii[lobe].xyz);
	}

	float relief = shape.form.x + shape.facets.w + 0.03;
	lower = max(lower - relief, vec3(-1.0));
	upper = min(upper + relief, vec3(1.0));
	lower.y = max(lower.y, shape.form.z - 0.03);
}

// Outward normal from the local distance gradient (tetrahedral differences, ~0.6 voxel).
vec3 rockLocalNormal(int archetype, vec3 local) {
	const float offset = 0.0095;
	const vec2 signs = vec2(1.0, -1.0);
	return normalize(
		signs.xyy * rockLocalDistance(archetype, local + signs.xyy * offset)
		+ signs.yyx * rockLocalDistance(archetype, local + signs.yyx * offset)
		+ signs.yxy * rockLocalDistance(archetype, local + signs.yxy * offset)
		+ signs.xxx * rockLocalDistance(archetype, local + signs.xxx * offset));
}

// Distance from a world point to one instance in metres. Beyond the bounding sphere the sphere
// distance is returned, which never overestimates.
float rockInstanceDistance(int index, vec3 worldPos) {
	vec3 offset = worldPos - rockCenter(index);
	float sphereDistance = length(offset) - rockRadius(index);
	if (sphereDistance > 0.05) {
		return sphereDistance;
	}

	float scale = rockScale(index);
	vec3 local = rockDirectionToLocal(index, offset) / scale;
	return rockLocalDistance(rockArchetypeIndex(index), local) * scale;
}

// ---- Acceleration grids ------------------------------------------------------------------------

// Pops the lowest set bit of a 64-bit instance mask and returns its index.
int rockPopMask(inout uvec2 mask) {
	if (mask.x != 0u) {
		int bit = findLSB(mask.x);
		mask.x &= mask.x - 1u;
		return bit;
	}

	int bit = 32 + findLSB(mask.y);
	mask.y &= mask.y - 1u;
	return bit;
}

uvec2 rockAllMask() {
	int count = rockCount();
	uint low = count >= 32 ? 0xffffffffu : ((1u << uint(count)) - 1u);
	uint high = count >= 64 ? 0xffffffffu : (count > 32 ? ((1u << uint(count - 32)) - 1u) : 0u);
	return uvec2(low, high);
}

float rockWorldCellSize() {
	return G.sim.x / float(ROCK_GRID_SIZE);
}

// Continuous world grid coordinates of a world XZ position.
vec2 rockWorldGridCoordinates(vec2 worldXZ) {
	return (worldXZ + 0.5 * G.sim.x) / rockWorldCellSize();
}

uvec2 rockWorldMask(vec2 worldXZ) {
	ivec2 cell = ivec2(floor(rockWorldGridCoordinates(worldXZ)));
	if (any(lessThan(cell, ivec2(0))) || any(greaterThanEqual(cell, ivec2(ROCK_GRID_SIZE)))) {
		return uvec2(0u);
	}

	return rockWorldCells[cell.y * ROCK_GRID_SIZE + cell.x];
}

// Orthonormal basis of the plane perpendicular to the sun: (right, up).
mat2x3 rockSunBasis() {
	vec3 sun = normalize(G.sunDir.xyz);
	vec3 reference = abs(sun.y) < 0.999 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0);
	vec3 right = normalize(cross(reference, sun));

	return mat2x3(right, cross(sun, right));
}

float rockSunCellSize() {
	return ROCK_SUN_GRID_EXTENT / float(ROCK_GRID_SIZE);
}

vec2 rockSunGridCoordinates(vec3 worldPos) {
	mat2x3 basis = rockSunBasis();
	vec2 projected = vec2(dot(worldPos, basis[0]), dot(worldPos, basis[1]));

	return (projected + 0.5 * ROCK_SUN_GRID_EXTENT) / rockSunCellSize();
}

uvec2 rockSunMask(vec3 worldPos) {
	ivec2 cell = ivec2(floor(rockSunGridCoordinates(worldPos)));
	if (any(lessThan(cell, ivec2(0))) || any(greaterThanEqual(cell, ivec2(ROCK_GRID_SIZE)))) {
		return uvec2(0u);
	}

	return rockSunCells[cell.y * ROCK_GRID_SIZE + cell.x];
}

// ---- Point queries -----------------------------------------------------------------------------

float rockDistanceNearest(vec3 worldPos, out int nearest) {
	nearest = -1;
	if (!rockEnabled()) {
		return 1.0e4;
	}

	// A rock that is not listed in this grid cell cannot reach into it, so the distance to the cell
	// boundary is a valid lower bound for every unlisted rock.
	vec2 grid = rockWorldGridCoordinates(worldPos.xz);
	vec2 inCell = fract(grid);
	float boundary = min(min(inCell.x, 1.0 - inCell.x), min(inCell.y, 1.0 - inCell.y)) * rockWorldCellSize();
	float closest = 1.0e4;

	uvec2 mask = rockWorldMask(worldPos.xz);
	while (any(notEqual(mask, uvec2(0u)))) {
		int index = rockPopMask(mask);
		float instanceDistance = rockInstanceDistance(index, worldPos);
		if (instanceDistance < closest) {
			closest = instanceDistance;
			nearest = index;
		}
	}

	return min(closest, boundary);
}

// Closest rock among those listed in the world grid cell of worldPos, with its index (-1 and
// 1e4 where none is listed). Exact up to the distance field wherever a rock is closer than
// ROCK_GRID_MARGIN, so contact tests (particles, sand stamps) can use it directly.
float rockDistanceListed(vec3 worldPos, out int nearest) {
	nearest = -1;
	float closest = 1.0e4;
	if (!rockEnabled()) {
		return closest;
	}

	uvec2 mask = rockWorldMask(worldPos.xz);
	while (any(notEqual(mask, uvec2(0u)))) {
		int index = rockPopMask(mask);
		float instanceDistance = rockInstanceDistance(index, worldPos);
		if (instanceDistance < closest) {
			closest = instanceDistance;
			nearest = index;
		}
	}

	return closest;
}

// Outward normal of one instance at a world position.
vec3 rockInstanceNormal(int index, vec3 worldPos) {
	vec3 local = rockToLocal(index, worldPos);
	return rockDirectionToWorld(index, rockLocalNormal(rockArchetypeIndex(index), local));
}

float rockDistance(vec3 worldPos) {
	int nearest;
	return rockDistanceNearest(worldPos, nearest);
}

vec3 rockNormal(vec3 worldPos) {
	int nearest;
	rockDistanceNearest(worldPos, nearest);
	if (nearest < 0) {
		return vec3(0.0, 1.0, 0.0);
	}

	vec3 local = rockToLocal(nearest, worldPos);
	return rockDirectionToWorld(nearest, rockLocalNormal(rockArchetypeIndex(nearest), local));
}

// ---- Ray queries -------------------------------------------------------------------------------

// Parametric entry and exit of a ray with an instance's bounding sphere; false when it misses.
bool rockBoundingInterval(int index, vec3 origin, vec3 direction, out float entry, out float exit) {
	vec3 toCenter = rockCenter(index) - origin;
	float along = dot(toCenter, direction);
	float radius = rockRadius(index);
	float missSquared = dot(toCenter, toCenter) - along * along;
	if (missSquared > radius * radius) {
		return false;
	}

	float halfChord = sqrt(radius * radius - missSquared);
	entry = along - halfChord;
	exit = along + halfChord;
	return exit > 0.0;
}

// Sphere tracing inside one instance. `tolerancePerMetre` is the allowed error per metre of travel
// (about one pixel for primary rays).
bool rockMarchInstance(int index, vec3 origin, vec3 direction, float start, float end,
		float tolerancePerMetre, int maxSteps, out float hitDistance) {
	float scale = rockScale(index);
	int archetype = rockArchetypeIndex(index);
	vec3 localOrigin = rockToLocal(index, origin);
	vec3 localDirection = rockDirectionToLocal(index, direction);
	float travel = start;
	hitDistance = end;

	for (int stepIndex = 0; stepIndex < maxSteps; stepIndex++) {
		if (travel > end) {
			return false;
		}

		float distanceToSurface = rockLocalDistance(archetype, localOrigin + localDirection * (travel / scale)) * scale;
		if (distanceToSurface < tolerancePerMetre * travel + 0.0004) {
			hitDistance = travel;
			return true;
		}

		travel += distanceToSurface * ROCK_MARCH_STEP_FACTOR;
	}

	return false;
}

bool rockRayIntersect(vec3 origin, vec3 direction, float maxDistance, out float hitDistance,
		out vec3 hitNormal, out int hitIndex) {
	hitDistance = maxDistance;
	hitNormal = vec3(0.0, 1.0, 0.0);
	hitIndex = -1;

	uvec2 mask = rockAllMask();
	while (any(notEqual(mask, uvec2(0u)))) {
		int index = rockPopMask(mask);
		float entry, exit;
		if (!rockBoundingInterval(index, origin, direction, entry, exit) || entry > hitDistance) {
			continue;
		}

		float candidate;
		if (rockMarchInstance(index, origin, direction, max(entry, 0.0), min(exit, hitDistance), 0.002, 48, candidate)) {
			hitDistance = candidate;
			hitIndex = index;
		}
	}

	if (hitIndex >= 0) {
		vec3 local = rockToLocal(hitIndex, origin + direction * hitDistance);
		hitNormal = rockDirectionToWorld(hitIndex, rockLocalNormal(rockArchetypeIndex(hitIndex), local));
	}

	return hitIndex >= 0;
}

// Soft visibility through one instance: 1 lit, 0 blocked, with a penumbra that widens with the
// distance to the occluder.
float rockInstanceVisibility(int index, vec3 origin, vec3 direction) {
	float entry, exit;
	if (!rockBoundingInterval(index, origin, direction, entry, exit)) {
		return 1.0;
	}

	float scale = rockScale(index);
	int archetype = rockArchetypeIndex(index);
	vec3 localOrigin = rockToLocal(index, origin);
	vec3 localDirection = rockDirectionToLocal(index, direction);
	float travel = max(entry, ROCK_SHADOW_START);
	float visibility = 1.0;

	for (int stepIndex = 0; stepIndex < 32 && travel < exit; stepIndex++) {
		float distanceToSurface = rockLocalDistance(archetype, localOrigin + localDirection * (travel / scale)) * scale;
		float penumbra = ROCK_PENUMBRA_SLOPE * travel + ROCK_PENUMBRA_MIN;
		visibility = min(visibility, clamp(0.5 + 0.5 * distanceToSurface / penumbra, 0.0, 1.0));
		if (visibility < 0.004) {
			return 0.0;
		}

		travel += max(distanceToSurface * ROCK_MARCH_STEP_FACTOR, 0.25 * penumbra);
	}

	return visibility * visibility * (3.0 - 2.0 * visibility);
}

// Visibility along a ray through every rock. Rays towards the sun use the sun grid (a handful of
// candidates); other directions test every instance's bounding sphere.
float rockSunVisibility(vec3 origin, vec3 direction) {
	if (!rockEnabled()) {
		return 1.0;
	}

	bool towardsSun = dot(direction, normalize(G.sunDir.xyz)) > 0.9999;
	uvec2 mask = towardsSun ? rockSunMask(origin) : rockAllMask();
	float visibility = 1.0;
	while (any(notEqual(mask, uvec2(0u))) && visibility > 0.0) {
		visibility *= rockInstanceVisibility(rockPopMask(mask), origin, direction);
	}

	return visibility;
}

// ---- Simulation grid ---------------------------------------------------------------------------

vec4 rockHeightTexel(ivec2 cell) {
	if (!rockEnabled()) {
		return vec4(ROCK_NO_HEIGHT, -ROCK_NO_HEIGHT, ROCK_NO_HEIGHT, 0.0);
	}

	int size = int(G.sim.y + 0.5);
	return texelFetch(uRockHeight, clamp(cell, ivec2(0), ivec2(size - 1)), 0);
}

// Top of the rock covering the sim cell under a world position, or ROCK_NO_HEIGHT.
float rockTopHeight(vec2 worldXZ) {
	ivec2 cell = ivec2(floor((worldXZ + 0.5 * G.sim.x) / G.sim.z));
	return rockHeightTexel(cell).r;
}

// Bed the shallow-water solver sees: the rock top where a rock rests on the sand (water piles up
// against it and flows around it), otherwise the sand itself.
float rockWaterBedCell(ivec2 cell, float sandHeight) {
	return max(sandHeight, rockHeightTexel(cell).b);
}

float rockWaterBedUv(vec2 uv, float sandHeight) {
	if (!rockEnabled()) {
		return sandHeight;
	}

	return max(sandHeight, textureLod(uRockHeight, uv, 0.0).b);
}

// True once the water solver (water_flux.comp, foam.comp) uses rockWaterBedCell as its bed. Until
// then the water flows through the rocks' cells and its surface sits on the sand. The water
// shaders are owned by the water engineer; see docs/sand_architecture.md, "Rocks", for the hook.
const bool ROCK_WATER_SOLVER_SEES_ROCKS = false;

// Bed under the simulated water depth at uv: what the solver currently integrates on.
float rockSimulatedBedUv(vec2 uv, float sandHeight) {
	return ROCK_WATER_SOLVER_SEES_ROCKS ? rockWaterBedUv(uv, sandHeight) : sandHeight;
}

// Foam source (same units as breakerPower in foam.comp) where the flow runs into a rock face:
// only the faces whose neighbour is a rock and that the velocity points at, i.e. upstream.
float rockImpactPower(ivec2 cell, vec2 velocity, float depth) {
	if (!rockEnabled() || depth < 0.004) {
		return 0.0;
	}

	const ivec2 faces[4] = ivec2[4](ivec2(-1, 0), ivec2(1, 0), ivec2(0, -1), ivec2(0, 1));
	float ownBed = rockHeightTexel(cell).b;
	float power = 0.0;
	for (int face = 0; face < 4; face++) {
		vec4 neighbour = rockHeightTexel(cell + faces[face]);
		bool rockFace = neighbour.a > 0.5 && neighbour.b > ownBed + 0.02;
		float approach = dot(velocity, vec2(faces[face]));
		if (rockFace && approach > 0.05) {
			power += approach * approach * approach / G.sim.z;
		}
	}

	return power;
}

// ---- Wetness -----------------------------------------------------------------------------------

vec2 rockOctahedralEncode(vec3 direction) {
	direction /= abs(direction.x) + abs(direction.y) + abs(direction.z);
	vec2 encoded = direction.y >= 0.0 ? direction.xz : (1.0 - abs(direction.zx)) * sign(direction.xz);
	return encoded * 0.5 + 0.5;
}

vec3 rockOctahedralDecode(vec2 uv) {
	vec2 folded = uv * 2.0 - 1.0;
	vec3 direction = vec3(folded.x, 1.0 - abs(folded.x) - abs(folded.y), folded.y);
	if (direction.y < 0.0) {
		direction.xz = (1.0 - abs(direction.zx)) * sign(direction.xz);
	}

	return normalize(direction);
}

ivec2 rockWetnessTileOrigin(int index) {
	int tile = int(rockInstances[index].material.w + 0.5);
	return ivec2(tile % ROCK_WETNESS_TILES_PER_ROW, tile / ROCK_WETNESS_TILES_PER_ROW) * ROCK_WETNESS_TILE;
}

// Wetness of the surface point at rock-local position `local` (bilinear inside the tile).
float rockSurfaceWetness(int index, vec3 local) {
	vec2 octahedral = rockOctahedralEncode(normalize(local + vec3(1.0e-5)));
	vec2 texel = clamp(octahedral * float(ROCK_WETNESS_TILE), vec2(0.5), vec2(float(ROCK_WETNESS_TILE) - 0.5));
	vec2 atlasSize = vec2(textureSize(uRockWetness, 0));

	return textureLod(uRockWetness, (vec2(rockWetnessTileOrigin(index)) + texel) / atlasSize, 0.0).r;
}

#endif
