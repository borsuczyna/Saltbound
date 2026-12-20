// Terrain vertex shader: camera-centred geometry clipmap generated procedurally (no vertex
// buffers; src/renderer/terrain_clipmap.rs). One indexed draw per level: the index buffer lists the
// quads of a level of M x M quads outside the square the next finer level draws, gl_VertexIndex is
// the grid point, so every point is shaded once instead of once per corner of each quad. The CPU
// snaps every level to the camera (first grid point and spacing in the push constants), so the
// levels and their holes always agree. Vertices morph onto the coarser grid towards the outer edge
// of each level, and height is a pure function of world XZ, so levels meet without cracks.
// Height = sand surface (B-spline of the main grid plus the fine relief near the player, read at a
// coarser mip by a camera-distance rule where vertices are sparser than relief texels)
// + band-limited procedural sand relief, suppressed on edited sand (prints, holes).
//
// Points well outside the view frustum, farther than any triangle they belong to can reach back
// into it, skip the sand surface: they take the bilinear height of the main grid.
//
// Push constants: p0.x = quads per side M, p0.y = level count, p0.z = spacing of this level (m),
// p0.w = level; p1.xy = first grid point of the level (index on the grid of its spacing).
#version 450

#include "sand_meso.glsl"
#include "sand_relief_surface.glsl"

layout(location = 0) out vec3 outWorldPos;

#include "beach_height.glsl"
#include "screen_jitter.glsl"

// How far (m) a point may lie outside a plane of the frustum and still belong to a visible
// triangle: the triangles around it (a few spacings), steep walls between neighbours and how far
// the bilinear height of a skipped point may lie from the sand surface.
const float FRUSTUM_SLACK = 3.0;
const float FRUSTUM_SLACK_PER_SPACING = 4.0;

// Signed distance of p to the side planes of the frustum (G.viewProj, no jitter); negative outside.
float frustumDistance(vec3 p) {
	mat4 m = G.viewProj;
	vec4 rowX = vec4(m[0].x, m[1].x, m[2].x, m[3].x);
	vec4 rowY = vec4(m[0].y, m[1].y, m[2].y, m[3].y);
	vec4 rowW = vec4(m[0].w, m[1].w, m[2].w, m[3].w);
	vec4 planes[4] = vec4[4](rowW + rowX, rowW - rowX, rowW + rowY, rowW - rowY);
	float inside = 1.0e9;
	for (int k = 0; k < 4; k++) {
		inside = min(inside, (dot(planes[k].xyz, p) + planes[k].w) / max(length(planes[k].xyz), 1.0e-6));
	}
	return inside;
}

void main() {
	int quadsPerSide = int(pc.p0.x + 0.5);
	float spacing = pc.p0.z;
	vec2 gridOrigin = vec2(-0.5 * G.sim.x + 0.5 * cellSize());
	vec2 cameraXZ = G.camPos.xz;
	int row = quadsPerSide + 1;
	ivec2 vertexIndex = ivec2(floor(pc.p1.xy + 0.5)) + ivec2(gl_VertexIndex % row, gl_VertexIndex / row);
	float domainHalf = 0.5 * G.sim.x - 0.5 * cellSize();

	// Geomorph: odd indices slide onto the even (coarser) grid towards the outer edge.
	vec2 vertexWorld = gridOrigin + vec2(vertexIndex) * spacing;
	float edgeDistance = max(abs(vertexWorld.x - cameraXZ.x), abs(vertexWorld.y - cameraXZ.y)) / spacing;
	float morph = smoothstep(0.25 * float(quadsPerSide) + 2.0, 0.5 * float(quadsPerSide) - 4.0, edgeDistance);
	vec2 oddness = vec2(vertexIndex & 1);
	vec2 morphedWorld = gridOrigin + (vec2(vertexIndex) - oddness * morph) * spacing;
	morphedWorld = clamp(morphedWorld, vec2(-domainHalf), vec2(domainHalf));

	float height = sampleSandHeight(morphedWorld);
	vec3 rough = vec3(morphedWorld.x, height, morphedWorld.y);
	if (frustumDistance(rough) > -(FRUSTUM_SLACK + FRUSTUM_SLACK_PER_SPACING * spacing)) {
		// Vertex spacing grows ~ distance / 128 (quads per level / 2): filter the relief accordingly.
		float cameraDistance = max(abs(morphedWorld.x - cameraXZ.x), abs(morphedWorld.y - cameraXZ.y));
		float detailFilter = cameraDistance / float(quadsPerSide);
		height = sandSurfaceHeightFiltered(morphedWorld, detailFilter) + sandDisplacement(morphedWorld, cameraXZ);
	}
	vec3 worldPos = vec3(morphedWorld.x, height, morphedWorld.y);

	vec4 clipPos = G.viewProj * vec4(worldPos, 1.0);
	clipPos = taaJitterClip(clipPos);

	outWorldPos = worldPos;
	gl_Position = clipPos;
}
