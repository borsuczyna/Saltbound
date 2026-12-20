#version 450
// Generated plants into the plant layer of the sun shadow map (depth only, no fragment shader).

#include "flora_vertex.glsl"

void main() {
	FloraPlaced placed = floraPlaceVertex(uint(gl_InstanceIndex), uint(gl_VertexIndex));
	gl_Position = floraFrame.shadowViewProj * vec4(placed.position, 1.0);
}
