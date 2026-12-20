#version 450
// Grass tussocks into the plant layer of the sun shadow map: blades at least a texel wide, so thin
// ones do not flicker.

#include "flora_grass_blade.glsl"

void main() {
	GrassPoint point = grassPoint(uint(gl_InstanceIndex), uint(gl_VertexIndex), floraFrame.clock.x, vec3(0.0), 0.0, floraFrame.shadowParams.y);
	gl_Position = floraFrame.shadowViewProj * vec4(point.position, 1.0);
}
