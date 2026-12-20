// A vertex of a generated plant (palms, young palms, shrubs) in the world: unpacked from the
// vertex buffer, scaled and turned by its instance, moved by the wind and, for low plants, by the
// bend field (wind gusts, feet, rocks, the swash), then carried to where the plant stands now
// (flora_ground.glsl: settled with the sand, or uprooted and lying). Low plants pivot at the ground:
// nothing moves at the foot, and the sway grows with the height above it. Shared by the view pass
// (flora.vert) and the sun shadow pass (flora_shadow.vert).
#ifndef FLORA_VERTEX_GLSL
#define FLORA_VERTEX_GLSL

#include "flora_wind.glsl"
#include "flora_bend.glsl"
#include "flora_ground.glsl"

// Height over which the stems of low plants come free of the ground (m at scale 1).
const float FLORA_ANCHOR_HEIGHT = 0.35;
// Share of the wind a lying, uprooted plant still shows (its leaves stir).
const float FLORA_LYING_WIND = 0.12;

struct FloraPlaced {
	vec3 position;
	vec3 normal;
	uint material;
	float param;
	float across;
	float occlusion;
	float sway;
	vec3 tint;
	float extra;           // height share of a trunk, share along a leaflet or leaf
	vec4 crown;            // world crown centre, radius
	vec3 foot;             // where the foot stands now
	float seed;
	uint entry;            // packed visible entry (dither band, level)
};

float floraFlexibility(uint material) {
	if (material == FLORA_LEAF) {
		return 0.6;
	}
	if (material == FLORA_RACHIS) {
		return 0.0;
	}
	if (material == FLORA_DRY_LEAF) {
		return 0.25;
	}

	return material == FLORA_SHRUB_LEAF ? 0.35 : 0.0;
}

float floraLeafSpan(uint material) {
	if (material == FLORA_LEAF || material == FLORA_DRY_LEAF) {
		return 0.9;
	}

	return material == FLORA_SHRUB_LEAF ? 0.16 : 0.0;
}

// The swash drags frond tips and leaves near the ground along the flow (all kinds): `water` is the
// lean in the water there, `above` the height over the foot.
bool floraNearWater(float above, float branch) {
	return above < 1.0 && branch > 0.0;
}

vec3 floraWaterDrag(vec2 water, float above, float branch, float scale) {
	return vec3(water.x, 0.0, water.y) * (0.1 * scale * branch * branch * (1.0 - smoothstep(0.2, 1.0, above)));
}

FloraPlaced floraPlaceVertex(uint visibleIndex, uint vertexIndex) {
	uvec2 visible = floraVisible[visibleIndex];
	FloraInstance instance = floraInstances[visible.x];
	FloraModel model = floraModels[instance.info.x];
	FloraVertex vertex = floraVertices[vertexIndex];
	FloraPose pose = floraGroundPose(visible.x, instance);

	vec3 foot = instance.positionScale.xyz;
	float scale = instance.positionScale.w;
	vec4 rotation = instance.rotation;
	vec4 normalBits = unpackSnorm4x8(vertex.normalMaterial);
	vec4 weights = unpackUnorm4x8(vertex.wind);
	bool palm = model.info.x == FLORA_KIND_PALM;

	FloraPlaced placed;
	placed.material = vertex.normalMaterial >> 24;
	placed.param = vertex.param;
	placed.across = float(vertex.acrossOcclusion & 0xffffu) / 65535.0;
	placed.occlusion = float((vertex.acrossOcclusion >> 16) & 0xffu) / 255.0;
	placed.sway = weights.x;
	vec4 tintExtra = unpackUnorm4x8(vertex.tint);
	placed.tint = tintExtra.rgb * 2.0;
	placed.extra = tintExtra.a;
	placed.seed = floraInstanceSeed(instance);
	placed.entry = visible.y;
	placed.foot = pose.pivot;
	placed.normal = normalize(floraRotate(pose.tilt, floraRotate(rotation, normalBits.xyz)));
	vec3 crownCentre = foot + floraRotate(rotation, model.crown.xyz * scale);
	placed.crown = vec4(floraPosePoint(pose, foot, crownCentre), model.crown.w * scale);

	vec3 rest = foot + floraRotate(rotation, vertex.position * scale);
	float above = rest.y - foot.y;
	float plantHeight = model.shape.x * scale;
	float heightShare = clamp(above / max(plantHeight, 0.1), 0.0, 1.0);
	// The baked sway weight is the trunk share of the crown a frond hangs on: on a young palm the
	// crown sits at the ground, so its own height share is what sways.
	if (!palm) {
		weights.x = min(weights.x, heightShare);
	}

	FloraWindInput windInput;
	windInput.rest = rest;
	windInput.foot = foot;
	windInput.crown = vec4(crownCentre, placed.crown.w);
	windInput.normal = floraRotate(rotation, normalBits.xyz);
	windInput.weights = weights;
	windInput.height = model.shape.x;
	windInput.scale = scale;
	windInput.swing = model.shape.y;
	windInput.flexibility = floraFlexibility(placed.material);
	windInput.span = floraLeafSpan(placed.material);
	windInput.stiffness = model.shape.w;
	windInput.seed = placed.seed;
	vec3 offset = floraWind(windInput, floraFrame.clock.x);

	if (!palm) {
		// Held at the foot: the stems come free of the ground over their lowest decimetres.
		offset *= smoothstep(0.0, FLORA_ANCHOR_HEIGHT * scale, above);
		// Shrubs and young palms give way to the player, rolling stones and the swash; their woody
		// stems follow the gusts of the bend field far less than grass does, the drag of the water
		// more. A small plant takes the water at its foot.
		float stiffness = max(model.shape.w, 1.0);
		vec2 water = floraWaterBendAt(foot.xz);
		vec2 lean = floraBendAt(foot.xz) / stiffness + water * (0.7 * inversesqrt(stiffness));
		offset += floraLeanDisplacement(lean, heightShare, plantHeight) * pose.rooted;
		if (floraNearWater(above, weights.y)) {
			offset += floraWaterDrag(water, above, weights.y, scale) * pose.rooted;
		}
	} else if (floraNearWater(above, weights.y)) {
		offset += floraWaterDrag(floraWaterBendAt(rest.xz), above, weights.y, scale);
	}
	offset *= mix(FLORA_LYING_WIND, 1.0, pose.rooted);

	placed.position = floraPosePoint(pose, foot, rest + offset);
	return placed;
}

#endif
