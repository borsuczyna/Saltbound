// Layout of the acoustic descriptor buffer (binding 130), shared with src/audio/descriptors.rs.
//
// The buffer is a grid of bins: azimuth sector x distance ring x feature. Every bin holds the
// RECEIVED acoustic intensity of one physical water process: the sum over water cells of
// (feature value per square metre) x (cell area) / (distance^2 + NEAR_FIELD^2), in unsigned fixed
// point (ACOUSTIC_FIXED_POINT counts per unit) so workgroups can reduce it with integer atomics.
//
// Sector s covers world azimuth atan(dz, dx) in [s, s + 1) * 2 pi / SECTORS - pi, measured from
// the listener. Rings are 3D distance classes (edges in ACOUSTIC_RING_EDGES); the last ring is
// unbounded. Index = (ring * SECTORS + sector) * FEATURES + feature.
#ifndef ACOUSTIC_LAYOUT_GLSL
#define ACOUSTIC_LAYOUT_GLSL

const uint ACOUSTIC_SECTORS = 16u;
const uint ACOUSTIC_RINGS = 6u;
const uint ACOUSTIC_FEATURES = 16u;
const uint ACOUSTIC_BIN_COUNT = ACOUSTIC_SECTORS * ACOUSTIC_RINGS * ACOUSTIC_FEATURES;

// Fixed point: 2^20 counts per unit of received intensity.
const float ACOUSTIC_FIXED_POINT = 1048576.0;

// Inner edges of rings 1..5 (m). Ring 0 starts at the listener.
const float ACOUSTIC_RING_EDGES[5] = float[5](2.0, 5.0, 10.0, 20.0, 45.0);

// The near pass covers every cell closer than this; the far pass samples the rest of the domain.
const float ACOUSTIC_NEAR_RADIUS = 20.0;

// Distance (m) below which a patch of water no longer gets louder (finite source size).
const float ACOUSTIC_NEAR_FIELD = 0.5;

// Feature indices.
const uint FEATURE_BREAKING = 0u;       // breaker dissipation: foam injection x depth x (0.5 + speed)
const uint FEATURE_ENTRAINED_AIR = 1u;  // entrained bubble volume per area
const uint FEATURE_BORE = 2u;           // advancing turbulent front (uprush)
const uint FEATURE_SHEET_FLOW = 3u;     // thin flow over sand, bed dissipation ~ speed^3
const uint FEATURE_BACKWASH = 4u;       // receding thin flow running down the beach face
const uint FEATURE_FIZZ = 5u;           // freshly drained saturated sand releasing air
const uint FEATURE_FOAM_POP = 6u;       // surface foam bubbles bursting
const uint FEATURE_TURBULENCE = 7u;     // velocity gradients in wetted flow (eddies, wakes)
const uint FEATURE_CHANNEL = 8u;        // fast flow confined between dry banks (trench, rivulet)
const uint FEATURE_POUR = 9u;           // water falling over a step (into a pit)
const uint FEATURE_LAPPING = 10u;       // slow oscillation of the waterline
const uint FEATURE_IMPACT = 11u;        // flow driven into a rock or a sand wall
const uint FEATURE_WET_AREA = 12u;      // wetted area (presence of water)
const uint FEATURE_CHANNEL_SPEED = 13u; // channel x speed (mean speed = this / channel)
const uint FEATURE_CHANNEL_DEPTH = 14u; // channel x depth (mean depth = this / channel)
const uint FEATURE_POUR_DROP = 15u;     // pour x drop height (mean drop = this / pour)

uint acousticBinIndex(uint ring, uint sector, uint feature) {
	return (ring * ACOUSTIC_SECTORS + sector) * ACOUSTIC_FEATURES + feature;
}

uint acousticRing(float distance) {
	uint ring = 0u;
	for (int edge = 0; edge < 5; ++edge) {
		ring += distance >= ACOUSTIC_RING_EDGES[edge] ? 1u : 0u;
	}
	return ring;
}

uint acousticSector(vec2 offsetXZ) {
	float azimuth = atan(offsetXZ.y, offsetXZ.x);
	float unit = (azimuth + 3.14159265) / 6.28318531;
	return min(uint(unit * float(ACOUSTIC_SECTORS)), ACOUSTIC_SECTORS - 1u);
}

#endif
