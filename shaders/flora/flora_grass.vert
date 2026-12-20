#version 450
// Grass tussocks, view pass: blades built from the vertex index (flora_grass_blade.glsl).

#define FLORA_VERTEX_STAGE
#include "flora_grass_blade.glsl"
#include "flora_varyings.glsl"
#include "screen_jitter.glsl"

void main() {
	float pixelAngle = 2.0 / abs(G.proj[1][1] * G.screen.y);
	GrassPoint point = grassPoint(uint(gl_InstanceIndex), uint(gl_VertexIndex), floraFrame.clock.x, G.camPos.xyz, pixelAngle, 0.0);
	uvec2 visible = floraVisible[gl_InstanceIndex];
	FloraInstance instance = floraInstances[visible.x];

	vWorldPos = point.position;
	vNormal = point.normal;
	vSurface = vec4(point.along, 0.5 + 0.5 * point.side, point.occlusion, floraEntryTerrainShadow(visible.y, point.along));
	vTint = point.albedo;
	vInfo = uvec2(FLORA_GRASS, visible.y);
	vCrown = vec4(instance.positionScale.xyz, 0.0);
	vSeed = floraInstanceSeed(instance);
	vExtra = point.along;
	vTrunkLength = 0.0;
	gl_Position = G.viewProj * vec4(point.position, 1.0);
	// TAA sub-pixel jitter, as every other opaque geometry applies it.
	gl_Position = taaJitterClip(gl_Position);
}
