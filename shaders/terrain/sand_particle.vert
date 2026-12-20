// Sand particle impostors: every alive particle is a camera-facing quad (6 vertices, drawn
// with one non-instanced indirect draw of 6 * alive vertices from the particle control block).
// The quad bounds a sphere stretched along the screen-space motion into a capsule (motion
// streaks of falling sand). It sits on the sphere's front plane so the fragment depth (written
// by sand_particle.frag) is never nearer than the rasterised one: early depth rejection stays on.
// Particles smaller than MIN_PIXEL_RADIUS are enlarged and dithered by their true coverage.
// Push constants: none.
#version 450

#include "sand_particles.glsl"
#include "screen_jitter.glsl"

layout(location = 0) out vec2 outLocal;        // capsule coordinates in units of the radius
layout(location = 1) flat out vec4 outCentre;  // xyz world centre, w = radius (m)
layout(location = 2) flat out vec4 outAxis;    // xyz unit stretch axis, w = half stretch (m)
layout(location = 3) flat out vec4 outSide;    // xyz unit side axis, w = pixel coverage (0..1)
layout(location = 4) flat out vec4 outNormal;  // xyz surface normal, w = 1 on a surface, 0 flying
layout(location = 5) flat out vec4 outLight;   // x = sun visibility, y = ambient, z = moisture, w = residue
layout(location = 6) flat out vec2 outAnchor;  // world XZ of the material anchor

// Rendered diameter relative to the cube root of the particle volume: a dense mass overlaps
// enough to read as one continuous surface.
const float SIZE_PER_VOLUME = 1.7;
const float MIN_DIAMETER = 0.006;
const float MAX_DIAMETER = 0.012;
const float RESIDUE_SCALE = 0.6;
const float MIN_PIXEL_RADIUS = 0.7;
// Exposure time of the motion streaks (s): sliding sand smears into streaks, falling sand
// only frays a little (the reference shows a hairy fringe, not long rain).
const float SLIDING_SHUTTER = 1.0 / 60.0;
const float FLYING_SHUTTER = 1.0 / 150.0;

const vec2 CORNERS[6] = vec2[6](
	vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
	vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)
);

void degenerate() {
	gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
	outLocal = vec2(0.0);
	outCentre = vec4(0.0);
	outAxis = vec4(0.0);
	outSide = vec4(0.0);
	outNormal = vec4(0.0);
	outLight = vec4(0.0);
	outAnchor = vec2(0.0);
}

void main() {
	uint particleIndex = uint(gl_VertexIndex) / 6u;
	vec2 corner = CORNERS[gl_VertexIndex % 6];
	SandParticle particle = sandParticles.particle[particleIndex];
	if (particleIndex >= sandParticleControl.aliveCount || particle.position.w <= 0.0) {
		degenerate();
		return;
	}

	vec3 centre = particle.position.xyz;
	vec3 toParticle = centre - G.camPos.xyz;
	float distance = length(toParticle);
	if (distance < 0.06) {
		degenerate();
		return;
	}

	vec4 light = sandParticleLight.particle[particleIndex];
	if (light.w < 0.0) {
		degenerate();
		return;
	}

	vec3 forward = toParticle / distance;
	bool residue = particle.velocity.w == SAND_PARTICLE_STATE_RESIDUE;
	float diameter = clamp(SIZE_PER_VOLUME * pow(particle.position.w, 1.0 / 3.0), MIN_DIAMETER, MAX_DIAMETER);
	float radius = 0.5 * diameter * (residue ? RESIDUE_SCALE : 1.0);

	// Sub-pixel particles: draw a minimum-size disc, keep their true area through dithering.
	float pixelsPerMetre = 0.5 * G.screen.y * abs(G.proj[1][1]) / distance;
	float coverage = 1.0;
	float radiusPixels = radius * pixelsPerMetre;
	if (radiusPixels < MIN_PIXEL_RADIUS) {
		coverage = (radiusPixels / MIN_PIXEL_RADIUS) * (radiusPixels / MIN_PIXEL_RADIUS);
		radius = MIN_PIXEL_RADIUS / pixelsPerMetre;
	}

	vec3 velocity = residue ? vec3(0.0) : particle.velocity.xyz;
	vec3 lateral = velocity - dot(velocity, forward) * forward;
	float lateralSpeed = length(lateral);
	vec3 axis = lateralSpeed > 1e-3 ? lateral / lateralSpeed : normalize(cross(forward, vec3(0.0, 1.0, 0.0)) + 1e-5);
	vec3 side = normalize(cross(forward, axis));
	bool flying = particle.velocity.w == SAND_PARTICLE_STATE_FLYING;
	float halfStretch = 0.5 * lateralSpeed * (flying ? FLYING_SHUTTER : SLIDING_SHUTTER);

	// Front plane of the sphere, grown so its perspective projection still covers the silhouette.
	float grow = distance / max(distance - radius, 1e-3);
	vec3 quadCentre = centre - forward * radius;
	vec2 extent = vec2(radius + halfStretch, radius) * grow;
	vec3 cornerWorld = quadCentre + axis * corner.x * extent.x + side * corner.y * extent.y;

	bool onSurface = !flying;

	outLocal = corner * extent / radius;
	outCentre = vec4(centre, radius);
	outAxis = vec4(axis, halfStretch);
	outSide = vec4(side, coverage);
	outNormal = vec4(onSurface ? sandOctahedralDecode(light.xy) : vec3(0.0, 1.0, 0.0), onSurface ? 1.0 : 0.0);
	outLight = vec4(light.z, light.w, particle.extra.x, residue ? 1.0 : 0.0);
	outAnchor = particle.extra.zw;

	vec4 clipPos = G.viewProj * vec4(cornerWorld, 1.0);
	clipPos = taaJitterClip(clipPos);
	gl_Position = clipPos;
}
