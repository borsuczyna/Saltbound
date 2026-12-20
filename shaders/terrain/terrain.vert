// Terrain vertex shader: camera-centred geometry clipmap generated procedurally (no vertex
// buffers). Instance = level; level k has spacing s0 * 2^k and covers +-(M/2) cells around the
// camera, skipping quads owned by the finer level. Vertices morph onto the coarser grid towards
// the outer edge of each level, and height is a pure function of world XZ, so levels meet without
// cracks. Height = sand surface (detail window near the player, bicubic sim height elsewhere,
// box-filtered by a camera-distance rule where vertices are sparser than detail texels)
// + band-limited procedural sand relief, suppressed on edited detail sand (prints, holes).
// Push constants: p0.x = quads per side M, p0.y = level count, p0.z = finest spacing in sim cells.
#version 450

#include "sand_meso.glsl"
#include "sand_detail_surface.glsl"

layout(location = 0) out vec3 outWorldPos;

const ivec2 CORNER_OFFSETS[6] = ivec2[6](
	ivec2(0, 0), ivec2(0, 1), ivec2(1, 0),
	ivec2(1, 0), ivec2(0, 1), ivec2(1, 1)
);

const float DEGENERATE_X = 1e6;

// Procedural relief fades with camera distance; finest resolved wavelength is ~4 vertex spacings.
float displacementCutoff(float cameraDistance) {
	return max(0.02, 0.0165 * cameraDistance);
}

float sandDisplacement(vec2 worldXZ, vec2 cameraXZ) {
	float cameraDistance = max(abs(worldXZ.x - cameraXZ.x), abs(worldXZ.y - cameraXZ.y));
	if (cameraDistance > 45.0) {
		return 0.0;
	}

	SandField field = sampleSandField(worldXZ);
	float relief = detailReliefScale(sandDetailAux(worldXZ));
	field.reliefScale = relief;
	field.rippleAmplitude *= relief;
	float fadeOut = 1.0 - smoothstep(25.0, 45.0, cameraDistance);

	return sandMesoHeight(field, worldXZ, displacementCutoff(cameraDistance)) * fadeOut;
}

void main() {
	int quadsPerSide = int(pc.p0.x + 0.5);
	float spacing = pc.p0.z * cellSize() * exp2(float(gl_InstanceIndex));
	vec2 gridOrigin = vec2(-0.5 * G.sim.x + 0.5 * cellSize());
	vec2 cameraXZ = G.camPos.xz;
	vec2 cameraIndex = (cameraXZ - gridOrigin) / spacing;

	// Level grid is centred on the camera snapped to even indices so coarser levels line up.
	vec2 centerIndex = 2.0 * floor(cameraIndex * 0.5 + 0.5);
	int quadIndex = gl_VertexIndex / 6;
	ivec2 quadCell = ivec2(quadIndex % quadsPerSide, quadIndex / quadsPerSide);
	ivec2 firstIndex = ivec2(centerIndex) - quadsPerSide / 2;
	ivec2 vertexIndex = firstIndex + quadCell + CORNER_OFFSETS[gl_VertexIndex % 6];

	// Skip quads that the next finer level draws.
	vec2 quadCenterIndex = vec2(firstIndex + quadCell) + 0.5;
	bool covered = false;
	if (gl_InstanceIndex > 0) {
		vec2 holeCenter = floor(cameraIndex + 0.5);
		float holeHalf = 0.25 * float(quadsPerSide);
		covered = all(lessThan(abs(quadCenterIndex - holeCenter), vec2(holeHalf)));
	}
	vec2 quadCenterWorld = gridOrigin + quadCenterIndex * spacing;
	float domainHalf = 0.5 * G.sim.x - 0.5 * cellSize();
	bool outside = any(greaterThan(abs(quadCenterWorld), vec2(domainHalf + spacing)));
	if (covered || outside) {
		gl_Position = vec4(DEGENERATE_X, DEGENERATE_X, 0.0, 1.0);
		outWorldPos = vec3(0.0);
		return;
	}

	// Geomorph: odd indices slide onto the even (coarser) grid towards the outer edge.
	vec2 vertexWorld = gridOrigin + vec2(vertexIndex) * spacing;
	float edgeDistance = max(abs(vertexWorld.x - cameraXZ.x), abs(vertexWorld.y - cameraXZ.y)) / spacing;
	float morph = smoothstep(0.25 * float(quadsPerSide) + 2.0, 0.5 * float(quadsPerSide) - 4.0, edgeDistance);
	vec2 oddness = vec2(vertexIndex & 1);
	vec2 morphedWorld = gridOrigin + (vec2(vertexIndex) - oddness * morph) * spacing;
	morphedWorld = clamp(morphedWorld, vec2(-domainHalf), vec2(domainHalf));

	// Vertex spacing grows ~ distance / 128 (quads per level / 2): filter the detail accordingly.
	float cameraDistance = max(abs(morphedWorld.x - cameraXZ.x), abs(morphedWorld.y - cameraXZ.y));
	float detailFilter = cameraDistance / float(quadsPerSide);
	float height = sandSurfaceHeightFiltered(morphedWorld, detailFilter) + sandDisplacement(morphedWorld, cameraXZ);
	vec3 worldPos = vec3(morphedWorld.x, height, morphedWorld.y);

	vec4 clipPos = G.viewProj * vec4(worldPos, 1.0);
	clipPos.xy += vec2(G.misc.y, G.misc.z) * clipPos.w;

	outWorldPos = worldPos;
	gl_Position = clipPos;
}
