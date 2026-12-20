#version 450
#include "sand_meso.glsl"
#include "sand_relief_surface.glsl"
#include "beach_height.glsl"
#include "scatter.glsl"
#include "screen_jitter.glsl"
layout(location=0) flat out vec3 centre;
layout(location=1) flat out vec3 radii;
layout(location=2) flat out vec4 orientation;

const vec2 corners[6] = vec2[6](vec2(-1,-1),vec2(1,-1),vec2(-1,1),vec2(-1,1),vec2(1,-1),vec2(1,1));

void main() {
	gl_Position = vec4(2,2,2,1);
	int side = int(pc.p0.x);
	ivec2 cell = ivec2(floor(G.camPos.xz/LITTER_CELL)) +
			ivec2(gl_InstanceIndex%side,gl_InstanceIndex/side) - side/2;
	BeachItem item;
	if (!beachItem(cell,item) || !uvInDomain(worldToUv(item.xz))) return;
	float bed = sandSurfaceHeight(item.xz);
	float cover = burial(item.xz,bed);
	if (bed < -0.24 || cover > 1.35*item.radius.y) return;
	float y = bed + sandDisplacement(item.xz,G.camPos.xz) - cover + 0.25*item.radius.y;
	centre = vec3(item.xz.x,y,item.xz.y);
	radii = item.radius;
	orientation = vec4(item.axis,item.kind,item.seed);
	vec4 view = G.view * vec4(centre,1.0);
	view.xy += corners[gl_VertexIndex]*radii.x*1.35;
	gl_Position = G.proj*view;
	gl_Position = taaJitterClip(gl_Position);
}
