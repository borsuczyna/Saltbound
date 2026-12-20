// Terrain vertex shader: procedural grid from the sand heightfield, no vertex buffers.
// Draw 6 * (N-1) * (N-1) vertices, two CCW-from-above triangles per cell.
#version 450

#include "terrain_common.glsl"

layout(location = 0) out vec3 outWorldPos;

const ivec2 CORNER_OFFSETS[6] = ivec2[6](
	ivec2(0, 0), ivec2(0, 1), ivec2(1, 0),
	ivec2(1, 0), ivec2(0, 1), ivec2(1, 1)
);

void main() {
	int cellsPerRow = gridSize() - 1;
	int quadIndex = gl_VertexIndex / 6;
	ivec2 cell = ivec2(quadIndex % cellsPerRow, quadIndex / cellsPerRow);
	ivec2 vertexCell = cell + CORNER_OFFSETS[gl_VertexIndex % 6];

	vec2 worldXZ = cellToWorld(vertexCell);
	float height = texelFetch(uT, vertexCell, 0).x;
	vec3 worldPos = vec3(worldXZ.x, height, worldXZ.y);

	vec4 clipPos = G.viewProj * vec4(worldPos, 1.0);
	clipPos.xy += vec2(G.misc.y, G.misc.z) * clipPos.w;

	outWorldPos = worldPos;
	gl_Position = clipPos;
}
