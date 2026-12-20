#version 450
// Generated plants (palms, young palms, shrubs), view pass: one indexed indirect draw per model
// and level (flora_cull.comp fills the counts). Vertices are pulled from binding 180; the
// instance comes from the visible list through gl_InstanceIndex (first instance = the draw's
// range of the list).

#define FLORA_VERTEX_STAGE
#include "flora_vertex.glsl"
#include "flora_varyings.glsl"
#include "screen_jitter.glsl"

void main() {
	FloraPlaced placed = floraPlaceVertex(uint(gl_InstanceIndex), uint(gl_VertexIndex));
	uvec2 visible = floraVisible[gl_InstanceIndex];
	FloraInstance instance = floraInstances[visible.x];
	FloraModel model = floraModels[instance.info.x];
	float heightShare = (placed.position.y - placed.foot.y) / max(model.shape.x * instance.positionScale.w, 0.1);

	vWorldPos = placed.position;
	vNormal = placed.normal;
	vSurface = vec4(placed.param, placed.across, placed.occlusion, floraEntryTerrainShadow(visible.y, heightShare));
	vTint = placed.tint;
	vInfo = uvec2(placed.material, visible.y);
	vCrown = model.info.x == FLORA_KIND_SHRUB ? vec4(0.0) : placed.crown;
	vSeed = placed.seed;
	vExtra = placed.extra;
	vTrunkLength = model.shape.z * instance.positionScale.w;
	gl_Position = G.viewProj * vec4(placed.position, 1.0);
	// TAA sub-pixel jitter, as every other opaque geometry applies it.
	gl_Position = taaJitterClip(gl_Position);
}
