// Images of the swash simulation core (bindings 150-169), shared by the simulation passes and
// every reader. One descriptor array per texel format; ping-pong pairs sit in two neighbouring
// slots and a bit of the parity mask says which of the two holds the current state.
//
// The simulation passes get the parity mask in pc.p3.w (as bits), everybody else in
// G.simGrid.w: the state after this frame's simulation. Mirrors src/sim/images.rs.
#ifndef SIM_IMAGES_GLSL
#define SIM_IMAGES_GLSL

#include "bindings.glsl"

// ---- rgba32f ----
#define SIM_RGBA32_COUNT 8
#define RGBA32_WATER 0        // pair: x depth, y velocity through +x face, z through +z face, w effective bed
#define RGBA32_DRIFT 2        // pair: material coordinates of the foam pattern, two phases
#define RGBA32_GROUND 4       // pair: water table, mean sand height, wiping so far, loss against the origin
#define RGBA32_WINDOW_SAND 6  // readback window: sand height, moisture, packing, bedrock
#define RGBA32_WINDOW_WATER 7 // readback window: depth, velocity x, velocity z, surface height

// ---- r32f ----
#define SIM_R32_COUNT 8
#define R32_LOAD 0            // pair: pressure head of solids pressing on the water
#define R32_DAMP 2            // pair: how wet the stones are that water ran over
#define R32_SAND 4            // pair: sand surface height
#define R32_SEEPAGE 6         // m/s of ground water welling up (+) or soaking in (-)
#define R32_ROOTS 7           // hold of the roots of the trees on the sand, 0..1 (sand_roots.glsl)

// ---- rg32f ---- (sampled and storage slots differ: the surface has one storage slot per mip)
#define SIM_RG32_SAMPLED 5
#define SIM_RG32_STORAGE 10
#define RG32_FREE 0           // level and depth of the free water around solids
#define RG32_BASE 1           // drawn surface before the fronts get their faces
#define RG32_ORIGIN 2         // undisturbed height, distance to the mean shoreline (positive inland)
#define RG32_SURFACE 3        // drawn surface (level, depth), SURFACE_MIPS levels
#define RG32_SURFACE_MIP(m) (3 + (m))
#define RG32_HIDDEN 4         // sand grid, change in this step: r by tools (the fine relief shows or cancels it), g by sliding
#define RG32_HIDDEN_STORE 9   // its storage slot

// ---- rgba16f ----
#define SIM_RGBA16_COUNT 15
#define RGBA16_FOAM 0         // pair: foam, entrained air, turbidity, wet line on solids
#define RGBA16_ZONE 2         // pair: per front block, where faces go (premultiplied)
#define RGBA16_ROLLER 4       // pair: per front block, roller velocity, strength, coverage
#define RGBA16_SAND_STATE 6   // pair: moisture, film, ripples, packing
#define RGBA16_SLOPE 8        // surface slope xz, roller intensity, propagation speed
#define RGBA16_FLOW 9         // velocity xz, breaking, rate of rise
#define RGBA16_FRONTS 10      // per front block: high, low, steepest slope, facing angle
#define RGBA16_RAFT 11        // per raft block: velocity * wet, wet
#define RGBA16_SOLIDS 12      // top, resting top, negated moving bottom, bottom
#define RGBA16_BODIES 13      // body map (sand grid, at most 2048): undersides of resting (r) and moving (g)
                              // bodies above the origin, b origin minus the top of fixed bodies; 1000 = none
#define RGBA16_BODIES_FINE 14 // fine body map around the visitor, texel for texel like the fine relief at half its
                              // side: r underside of all bodies above the origin, g origin minus the top of fixed ones

// Pair bits of the parity mask.
#define PAIR_WATER 0
#define PAIR_DRIFT 1
#define PAIR_GROUND 2
#define PAIR_LOAD 3
#define PAIR_DAMP 4
#define PAIR_SAND 5
#define PAIR_FOAM 6
#define PAIR_ZONE 7
#define PAIR_ROLLER 8
#define PAIR_SAND_STATE 9

layout(set=0, binding=151) uniform sampler2D uSimRgba32[SIM_RGBA32_COUNT];
layout(set=0, binding=152, rgba32f) uniform image2D iSimRgba32[SIM_RGBA32_COUNT];
layout(set=0, binding=153) uniform sampler2D uSimR32[SIM_R32_COUNT];
layout(set=0, binding=154, r32f) uniform image2D iSimR32[SIM_R32_COUNT];
layout(set=0, binding=155) uniform sampler2D uSimRg32[SIM_RG32_SAMPLED];
layout(set=0, binding=156, rg32f) uniform image2D iSimRg32[SIM_RG32_STORAGE];
layout(set=0, binding=157) uniform sampler2D uSimRgba16[SIM_RGBA16_COUNT];
layout(set=0, binding=158, rgba16f) uniform image2D iSimRgba16[SIM_RGBA16_COUNT];

#ifdef SIM_PASS
uint simParity() { return floatBitsToUint(pc.p3.w); }
#else
uint simParity() { return floatBitsToUint(G.simGrid.w); }
#endif

// Slot of the current state of a pair, and of the one the pass writes.
int simRead(int base, int pair) { return base + int((simParity() >> uint(pair)) & 1u); }
int simWrite(int base, int pair) { return base + 1 - int((simParity() >> uint(pair)) & 1u); }

// Water grid: cells per side and metres per cell (G.simGrid.xy).
float waterCells() { return G.simGrid.x; }
float waterDx() { return G.simGrid.y; }

// World XZ <-> uv of the simulated square.
vec2 simUv(vec2 xz) { return xz / G.sim.x + 0.5; }

// ---- The sand of the main grid (shaders/sim/sand_grid) ----

// Sand under the undisturbed beach that can be dug (m): the island's sand depth.
#define SAND_DEPTH 3.0

int simSandSlot() { return simRead(R32_SAND, PAIR_SAND); }

// Sand surface height of the main grid at uv, bilinear.
float simSandHeight(vec2 uv) { return textureLod(uSimR32[simSandSlot()], uv, 0.0).r; }

// x moisture 0..1, y water film 0..1, z ripple amplitude 0..1, w packing -1 (stamped) .. 1 (poured).
vec4 simSandState(vec2 uv) {
	return textureLod(uSimRgba16[simRead(RGBA16_SAND_STATE, PAIR_SAND_STATE)], uv, 0.0);
}

// x undisturbed height, y distance to the mean shoreline (positive inland).
vec2 simSandOrigin(vec2 uv) { return textureLod(uSimRg32[RG32_ORIGIN], uv, 0.0).xy; }

// Nothing is dug below this height (SAND_DEPTH under the undisturbed beach).
float simSandFloor(vec2 uv) { return simSandOrigin(uv).x - SAND_DEPTH; }

// The solver and the surface must agree on which gaps are closed to water: a solid whose
// underside is this close to the bed seals the column.
bool touchesBed(float bottom, float bed) { return bottom <= bed + 0.03; }

#endif
