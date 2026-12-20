// Parameters of the swash simulation core (binding 150), written once per frame before the
// simulation (vkCmdUpdateBuffer). Mirrors src/sim/params.rs (std430).
#ifndef SIM_PARAMS_GLSL
#define SIM_PARAMS_GLSL

#define MAX_WATER_STEPS 20
#define SWELL_COUNT 12
// One swell stage per solver substep, and one for the moment that is drawn.
#define SWELL_DRAWN MAX_WATER_STEPS
#define SAND_MAX_OPS 16
#define SAND_MAX_MOVERS 64

// The water solver's parameters of one substep (swash Water.ts, WaterParams).
struct WaterStep {
	vec4 a; // dt, dx, time at the end of the substep, frame dt
	vec4 b; // sea level, gravity, Manning roughness, calm (viscosity against short waves, m^2/s)
	vec4 c; // rim width (m), rim rate, foam gain, foam life (s)
	vec4 d; // drift reset (bits), reset (0/1), drift cycle, seepage gain
};

// The swell at one moment (swash longwaves.ts, SeaState) plus the big solitary wave.
struct SwellStage {
	vec4 wave[SWELL_COUNT]; // kx, kz, omega, phase at this moment wrapped to [-pi, pi)
	vec4 amp[SWELL_COUNT];  // amplitude, velocity factor c / h, direction x, direction z
	vec4 heading;           // xy travel direction of the swell, z shelf depth, w far depth
	vec4 big;               // solitary wave: crest position along the heading (m), height, half width (m), celerity
};

// Sand (swash SandNext.ts, SandParams).
struct SandStep {
	vec4 a; // domain (m), cells per side, dx (m), dt (s)
	vec4 b; // sea level, film time (s), transport, levelling
	vec4 c; // scour, recovery (s), pace, reach (m)
	vec4 d; // wake (m), frame, wake all tiles (0/1), settle (0/1)
	vec4 e; // bodies (0/1), movers, ops, unused
};

layout(std430, set=0, binding=150) readonly buffer SimParams {
	WaterStep water[MAX_WATER_STEPS];
	SwellStage swell[MAX_WATER_STEPS + 1];
	SandStep sand;
	vec4 tools[SAND_MAX_OPS * 3];   // operations of the sand tools, see sand_shapes.glsl
	vec4 movers[SAND_MAX_MOVERS];   // bodies the sand settles around: centre xyz, reach (m)
	vec4 motions[SAND_MAX_MOVERS];  // their velocity over the ground: xz (m/s), unused, unused
} uSimParams;

#endif
