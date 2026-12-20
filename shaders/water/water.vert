#version 450
// Water surface vertex shader: camera-centred log-spaced polar grid, no vertex buffers.
// Outside the sim domain the FFT ocean is used; inside, the simulated surface; blended at the border.
// pc.p0 = (segments, rings, innerRadius, outerRadius)

#include "water_common.glsl"
#include "water_far_swell.glsl"
#include "screen_jitter.glsl"

layout(location = 0) out vec3 outWorldPos;
layout(location = 1) out vec2 outSimUV;
layout(location = 2) out float outOceanHeight;

const vec2 CORNER_OFFSETS[6] = vec2[6](
	vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
	vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0)
);

// Polar grid vertex position (xz, world) for the current vertex index.
vec2 gridPositionXZ() {
	int segments = int(pc.p0.x);
	int rings = int(pc.p0.y);
	float innerRadius = pc.p0.z;
	float outerRadius = pc.p0.w;

	int quad = gl_VertexIndex / 6;
	int corner = gl_VertexIndex % 6;
	int ring = quad / segments;
	int segment = quad % segments;

	vec2 offset = CORNER_OFFSETS[corner];
	float ringIndex = float(ring) + offset.y;
	float segmentIndex = float(segment) + offset.x;

	// Shift logarithmic samples from underfoot into the breaking zone.
	// At 10 m the previous spacing was ~30 cm, nearly two simulation cells.
	// Join to the offshore grid with a continuous first derivative.
	float split = floor(0.45 * float(rings));
	float spacing = (22.0 - innerRadius) / split;
	float t = max(0.0, ringIndex - split) / (float(rings) - split);
	float linear = spacing * (float(rings) - split) / 22.0;
	float exponent = linear * t + (log(outerRadius / 22.0) - linear) * t * t;
	float radius = ringIndex <= split ? innerRadius + spacing * ringIndex : 22.0 * exp(exponent);
	float angle = 2.0 * WATER_PI * segmentIndex / float(segments);

	return G.camPos.xz + radius * vec2(cos(angle), sin(angle));
}

// FFT ocean position with horizontal choppiness faded in the distance, plus the long-crested swell.
vec3 oceanSurfacePosition(vec2 xz, float distanceToCamera) {
	vec3 displacement = oceanDisplacement(xz);
	displacement.xz *= 1.0 - smoothstep(1500.0, 6000.0, distanceToCamera);
	displacement.y += farSwellHeight(xz, distanceToCamera);
	return vec3(xz.x, 0.0, xz.y) + displacement;
}

// Level of the drawn surface (dry cells lie on the bed; the fragment shader reconstructs the
// per-pixel height and discards dry pixels). Far from the camera the mesh reads coarser mips.
float simSurfaceHeight(vec2 uv, float distanceToCamera) {
	float lod = clamp(log2(max(distanceToCamera, 1.0) / 24.0), 0.0, 5.0);
	return simDrawnLod(uv, lod).x;
}

void main() {
	vec2 xz = gridPositionXZ();
	float distanceToCamera = distance(xz, G.camPos.xz);

	vec3 position = oceanSurfacePosition(xz, distanceToCamera);
	outOceanHeight = position.y;
	vec2 uv = waterSimUV(xz);
	float simWeight = waterSimWeight(xz);

	if (simWeight > 0.0) {
		float simHeight = simSurfaceHeight(uv, distanceToCamera);
		position.y = mix(position.y, simHeight, simWeight);
		position.xz = mix(position.xz, xz, simWeight);
	}

	vec4 clip = G.viewProj * vec4(position, 1.0);
	clip = taaJitterClip(clip);

	outWorldPos = position;
	outSimUV = uv;
	gl_Position = clip;
}
