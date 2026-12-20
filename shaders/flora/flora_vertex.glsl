// A vertex of a generated plant (palms, young palms, shrubs) in the world: unpacked from the
// vertex buffer, scaled and turned by its instance, moved by the wind and, for low plants, by the
// bend field. Shared by the view pass (flora.vert) and the sun shadow pass (flora_shadow.vert).
#ifndef FLORA_VERTEX_GLSL
#define FLORA_VERTEX_GLSL

#include "flora_wind.glsl"
#include "flora_bend.glsl"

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

FloraPlaced floraPlaceVertex(uint visibleIndex, uint vertexIndex) {
	uvec2 visible = floraVisible[visibleIndex];
	FloraInstance instance = floraInstances[visible.x];
	FloraModel model = floraModels[instance.info.x];
	FloraVertex vertex = floraVertices[vertexIndex];

	vec3 foot = instance.positionScale.xyz;
	float scale = instance.positionScale.w;
	vec4 rotation = instance.rotation;
	vec4 normalBits = unpackSnorm4x8(vertex.normalMaterial);
	vec4 weights = unpackUnorm4x8(vertex.wind);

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
	placed.normal = normalize(floraRotate(rotation, normalBits.xyz));
	placed.crown = vec4(foot + floraRotate(rotation, model.crown.xyz * scale), model.crown.w * scale);

	vec3 rest = foot + floraRotate(rotation, vertex.position * scale);
	FloraWindInput windInput;
	windInput.rest = rest;
	windInput.foot = foot;
	windInput.crown = placed.crown;
	windInput.normal = placed.normal;
	windInput.weights = weights;
	windInput.height = model.shape.x;
	windInput.scale = scale;
	windInput.swing = model.shape.y;
	windInput.flexibility = floraFlexibility(placed.material);
	windInput.span = floraLeafSpan(placed.material);
	windInput.stiffness = model.shape.w;
	windInput.seed = placed.seed;
	vec3 position = rest + floraWind(windInput, floraFrame.clock.x);

	// Shrubs and young palms give way to the player and to rolling stones; their woody stems
	// follow the gusts of the bend field far less than grass does.
	if (model.info.x != FLORA_KIND_PALM) {
		vec2 lean = floraBendAt(foot.xz) / max(model.shape.w, 1.0);
		position += floraLeanDisplacement(lean, weights.x, model.shape.x * scale);
	}

	placed.position = position;
	return placed;
}

#endif
