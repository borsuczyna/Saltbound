// Parameters of the swash simulation core (binding 150), written once per frame before the
// simulation (vkCmdUpdateBuffer). Mirrors src/sim/params.rs (std430).
#ifndef SIM_PARAMS_GLSL
#define SIM_PARAMS_GLSL

#define MAX_WATER_STEPS 20
#define SWELL_COUNT 12
// One swell stage per solver substep, and one for the moment that is drawn.
#define SWELL_DRAWN MAX_WATER_STEPS
#define SAND_MAX_OPS 16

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
	vec4 a; // domain, cells, dx, dt
	vec4 b; // sea level, film time, transport, levelling
	vec4 c; // scour, recovery, pace, reach
	vec4 d; // wake, frame (bits), wake all (bits), settle (bits)
	vec4 e; // detail map centre x, z, half extent, bodies (bits)
	vec4 f; // mover count (bits), transit side (bits), unused, unused
};

layout(std430, set=0, binding=150) readonly buffer SimParams {
	WaterStep water[MAX_WATER_STEPS];
	SwellStage swell[MAX_WATER_STEPS + 1];
	SandStep sand;
	vec4 toolCount;               // x = ops (bits)
	vec4 tools[SAND_MAX_OPS * 3]; // see shaders/sim/sand/sand_tools.glsl
	vec4 detail[4];               // see shaders/sim/sand/detail_common.glsl
} uSimParams;

#endif
