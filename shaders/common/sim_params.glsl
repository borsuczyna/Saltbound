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
#define SAND_MAX_BOULDERS 64
#define SAND_MAX_SWEEPS 16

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
	vec4 f; // centre of the fine body map x, z, half its side less a margin (m), transit grid side (cells)
	vec4 g; // transit half read in this step (0/1), fine relief on (0/1), unused, unused
};

// The fine relief around the visitor (swash DetailField.ts, SandDetail).
struct ReliefStep {
	vec4 a; // domain (m), texel (m), cell of the main grid (m), dt (s)
	vec4 b; // pace, window centre x, z (m), side of the fine body map (m)
	vec4 c; // first tile of the window x, z, tiles per side, pages per side of the domain
	vec4 d; // most jobs, tiles in the bank, frame, bodies in the fine body map (0/1)
	vec4 e; // boulders, settle (0/1), tiles of the main grid per side, transit grid side (cells)
};

layout(std430, set=0, binding=150) readonly buffer SimParams {
	WaterStep water[MAX_WATER_STEPS];
	SwellStage swell[MAX_WATER_STEPS + 1];
	SandStep sand;
	vec4 tools[SAND_MAX_OPS * 3];   // operations of the sand tools, see sand_shapes.glsl
	vec4 movers[SAND_MAX_MOVERS];   // bodies the sand settles around: centre xyz, reach (m)
	vec4 motions[SAND_MAX_MOVERS];  // their velocity over the ground: xz (m/s), unused, unused
	ReliefStep relief;
	vec4 boulders[SAND_MAX_BOULDERS]; // small bodies lying still near the visitor: centre xyz, radius (m)
	vec4 sweeps[SAND_MAX_SWEEPS * 2]; // fast bodies drawn along their way: (instance, steps), (way since the last step xyz)
} uSimParams;

#endif
