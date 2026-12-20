# Sand system architecture

Target: sand that behaves like the reference game "The Most Realistic Game" (O. St-Laurent).
Film analysis: `B:\Saltbound_work\film\analysis\REPORT.md` (sections 1-9; section 9 corrects the
earlier claims about airborne sand - read it).

## What the reference does

- Sand at rest is a heightfield with ~1 cm detail near the player (individual toes in footprints,
  raised rims, steep cut walls that never collapse, pebble holes and grooves).
- Grabbing instantly cuts a flat disc (dry) or a box (wet) out of the ground, leaving a hole with
  vertical walls. The lifted piece is a rigid, light, sand-textured block with its own cast shadow;
  it does not crumble while carried.
- Releasing over open sand: the block dissolves into a falling mass of sand that lands within
  ~0.25 s as a smooth dome (1.2-1.5x the disc width) that slumps briefly to ~30-35 degrees.
- Releasing over a rock: the sand lands on the rock, spreads into a sheet in about one frame, then
  flows down the rock surface in many thin rivulets following its slope for ~0.6-1 s, pours off the
  lower edge and builds a small heap at the rock base. A thin speckled residue stays on the rock.
- Wet sand holds much steeper walls (~70 degrees) than dry sand (~33 degrees).

## Representation

| Layer | Where | Resolution | Storage |
|---|---|---|---|
| Sim heightfield T | whole 160 m domain | cell = 160 m / N (10.4 cm ultra) | `iTsrc/iTdst` (r height, g moisture, b disturbance, a bedrock) |
| Detail window | N_c = N_d / 8 sim cells around the player | texel = cell / 8 (1.3 cm ultra, 1.95 cm high) | `iSandDetail` r32f absolute height, `iSandDetailAux` rgba8 |
| Particles | anywhere | one particle = a small sand volume | SSBO binding 97 + control block 98 |
| Held clumps | carried by the player | 128 x 128 surface per clump | SSBO 99 + `iClumpSurface` array (100/101) |

N_d = 2048 on ultra (26.7 m window), 1024 otherwise. The window is toroidal: global detail texel
k lives at slot k mod N_d, so scrolling moves no data. It re-centres when the player moves more
than 1/8 of the window from its centre (`src/sim/sand/window.rs`).

Invariant: the mean of every 8 x 8 detail block equals its sim cell height. Volume is therefore
identical in both representations and the water / erosion solvers keep working on T unchanged.

## Frame order (`src/sim/solver.rs`, `src/sim/sand/mod.rs`)

1. Coarse sim: tool (legacy coarse brush), avalanche, water, erosion on T.
2. `sand_detail_sync.comp` MEASURE + APPLY: coarse changes since the last resolve are pushed into
   the detail blocks (bilinear between cell centres, then corrected so the block mean is exact);
   cells that entered the window are initialised from the bicubic sim surface.
3. `DetailEditing` (detail agent): tool stamps, footprints, rock contact, detail relaxation.
4. `ClumpSystem` (clump agent): cut, carry, release.
5. `ParticleSystem` (particle agent): flight, sliding, residue, deposition via the deposit images.
6. `sand_detail_sync.comp` RESOLVE: block means written back into T in place (lowering under
   standing water raises the water depth so the surface stays level), sync state updated.

Edits of the detail window may change heights freely; RESOLVE carries their volume into T.
Edits must respect bedrock (T.a) and should never create or destroy volume except through the
tools that are meant to (legacy deposit from inventory).

## Shared GLSL API

- `shaders/common/sand_detail.glsl`: window addressing (`detailTexelAt`, `detailSlot`,
  `detailTexelToWorld`, `detailTexelInWindow`, `detailCellInWindow`, `detailWeight`) and the ONE
  surface query everyone uses: `sandSurfaceHeight(xz)`, `sandSurfaceSlope(xz)`,
  `sandSurfaceNormal(xz)`, `sandDetailAux(xz)`.
- `shaders/common/sand_particles.glsl`: `SandParticle` (3 vec4), control block, states,
  `sandParticleSunVisibility()`.
- `shaders/common/sand_clump.glsl`: `SandClump`, `sandClumpSunVisibility()`.
- `shaders/terrain/sand_shading.glsl`: `shadeSand(SandSurface, SandLighting)` - the terrain
  material, used for terrain, clumps and particles so everything is the same sand.
- Deposits: `iSandDeposit` (detail grid) and `iCoarseDeposit` (sim grid), r32ui fixed point
  1e-6 m of height (`DETAIL_DEPOSIT_SCALE`), accumulated with `imageAtomicAdd`; the owner of the
  particle system applies and clears them every frame.

## Bindings

90-101 are used (see `shaders/common/bindings.glsl`, `src/vulkan/descriptors.rs`). 102-109 are
reserved for the sand system: 102-103 detail agent, 104-105 clump agent, 106-109 particle agent.
Globals gained `G.detail` (origin texel xy, texel size, texels per side).

## Ownership (parallel work)

| Area | Owner | Files |
|---|---|---|
| Detail editing, relaxation, terrain rendering of the detail | detail agent | `src/sim/sand/detail_editing.rs`, `shaders/sim/sand_detail_*.comp` (except sync), `shaders/terrain/terrain.vert`, terrain normals / material hooks, `src/renderer/terrain_clipmap.rs`, footprints |
| Held clumps | clump agent | `src/sim/sand/clump.rs`, `shaders/common/sand_clump.glsl`, `shaders/sim/sand_clump*.comp`, `shaders/terrain/sand_clump.*`, `src/renderer/clump_draw.rs`; removes the old handful system |
| Particles | particle agent | `src/sim/sand/particles.rs`, `shaders/common/sand_particles.glsl`, `shaders/sim/sand_particle*.comp`, `shaders/terrain/sand_particle.*`, `src/renderer/particle_draw.rs` |

Shared files (`bindings.glsl`, `descriptors.rs`, `scene.rs`, `game.rs`, `tools.rs`, `terrain.frag`)
may be touched by every owner, but only with small, additive edits in clearly separated blocks.

## Rocks

Granite boulders of the reference film (study and measurements: `B:/Saltbound_work/film/rocks/REPORT.md`).
Owner: rock agent. Files: `src/world/rocks/*` (archetypes, placement, sand bowls),
`src/renderer/rocks/*` (GPU layout, resources, per-frame recording), `shaders/rocks/*`,
`shaders/common/rock_field.glsl`. `shaders/lighting/rock_geometry.glsl` is now a thin adapter
that keeps `ptRock()` / `ptRockVisibility()` for the path tracer and GI.

Representation:
- 8 archetypes (pillow_cross, split_boulder, egg_block, slab, wedge, tafoni, loaf, cobble) built
  from ellipsoid lobes, a rounded random polytope (flat weathered faces), a flat base, lumps,
  pits and joint cracks (`shaders/rocks/rock_shape.glsl`). Each is baked once into a 128^3 tile
  of an r16f distance atlas (512 x 256 x 128, local box [-1, 1]^3, `rock_bake.comp`).
- Up to 64 instances: archetype + quaternion + uniform scale + material parameters
  (`RockInstance`, 64 B). Placement is deterministic (`placement.rs`): composed groups for the
  presets plus a power-law scatter, embedded 10-30 % of their height in the sand.
- Sand bowls: when the terrain is built the moat and the raised rim are stamped into the sand
  around every rock, volume conserving (`sand_bed.rs`), so the sand systems see ordinary sand.
- Drawing: one proxy box per instance (`rock_field.vert`, 36 vertices, no buffers), sphere
  traced in `rock_field.frag`, which writes the exact depth.

Frame order (`src/renderer/frame.rs`):
1. `rocks_prepare` (before the sim): upload of pending instances, one-time bake, world / sun
   acceleration grids (`rock_grid.comp`, every frame), sim-grid rock height map
   (`rock_height_map.comp`, only after an upload or a terrain reset).
2. sim (unchanged).
3. `rocks_wetness` (after the sim): per-instance octahedral wetness maps follow the water
   (`rock_wetness.comp`): wet below the water surface plus run-up, drying with tau = 14 s.
4. opaque pass: rock proxies after the terrain.

Shared GLSL API (`shaders/common/rock_field.glsl`, include it anywhere after `bindings.glsl`):
- `rockEnabled()`, `rockCount()`, `rockCenter/Scale/Radius/ArchetypeIndex(i)`,
  `rockToLocal / rockToWorld`, `rockDirectionToLocal / ToWorld`.
- `rockDistance(p)`, `rockNormal(p)`: signed distance (m) and outward normal of the nearest rock.
- `rockRayIntersect(o, d, maxT, out t, out n, out index)`: closest hit.
- `rockSunVisibility(o, d)`: soft [0, 1] visibility through all rocks (sun direction uses the
  sun grid; other directions test every bounding sphere). Use it for shadows on sand, clumps,
  particles and water.
- `rockTopHeight(xz)`: top of the rock above xz or `ROCK_NO_HEIGHT`.
- `rockWaterBedCell(cell, sand)`, `rockWaterBedUv(uv, sand)`: the obstacle bed for the water
  (rock top where a rock rests on the sand, else the sand).
- `rockImpactPower(cell, velocity, depth)`: foam source where the flow runs into a rock face.
- `rockSurfaceWetness(index, local)`: [0, 1] wetness of a surface point.

Bindings: 120 field buffer (archetypes + instances), 121 grids, 122 / 123 distance atlas
(sampler / image), 124 / 125 sim-grid height map (r top, g bottom, b water bed, a coverage),
126 / 127 wetness atlas. 128-129 are reserved. The Globals UBO is unchanged (`G.rock.w` = enabled).

Water hook (NOT applied, the water shaders belong to the water engineer). Rocks become
obstacles in the shallow-water solver with three one-line edits, proposed in
`B:/Saltbound_work/film/rocks/water_hook_proposal.diff`:
- `water_flux.comp`: `#include "rock_field.glsl"`; use `rockWaterBedCell(cell, sand)` instead of
  the raw sand height for `bedHeight`, `neighbourBed` and in `surfaceOffset`.
- `foam.comp`: the same for `eta` and `jump`, plus `power += rockImpactPower(cell, water.gb, water.r);`
  before the bubbles are advected (foam caps upstream of rocks, wakes downstream).
- then set `ROCK_WATER_SOLVER_SEES_ROCKS = true` in `rock_field.glsl` so the wetness and the
  rock shading read the water surface on the same bed.
The water renderer (`water_common.glsl`) can keep the plain sand bed: inside a rock cell the
water depth is zero and the rock hides the surface.
