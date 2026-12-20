# Sand system architecture

Target: sand that behaves like the reference game "The Most Realistic Game" (O. St-Laurent).
Film analysis: `B:\Saltbound_work\film\analysis\REPORT.md` (sections 1-9; section 9 corrects the
earlier claims about airborne sand - read it).

## What the reference does

- Sand at rest is a heightfield with ~1 cm detail near the player (individual toes in footprints,
  raised rims, steep cut walls that never collapse, pebble holes and grooves).
- Grabbing instantly cuts a flat disc (dry) or a box (wet) out of the ground, leaving a hole with
  vertical walls. The lifted piece is a rigid, light, sand-textured block with its own cast shadow;
  it does not crumble while carried. (Our version deliberately differs: see "Held sand" below.)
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
| Held clumps | carried by the player | 128 x 128 cut surface, up to 49152 grains, 64^3 density grid | SSBO 99 + `iClumpSurface` array (100/101) + SSBO 104 (grid + grains) |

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

90-101 and 104 are used (see `shaders/common/bindings.glsl`, `src/vulkan/descriptors.rs`). 102-109 are
reserved for the sand system: 102-103 detail agent, 104-105 clump agent, 106-109 particle agent.

## Held sand (clump agent)

Design change requested by the user: the held sand is neither a rigid block nor loose balls. The
cut is always round (disc in dry sand, taller cylinder in wet sand), made in one frame. The cut sand
becomes a cloud of grains pulled towards the hold point into one dense, lumpy ball. Grains that are
close together merge into ONE surface: every frame they are splatted into a 64^3 density grid
around the cloud, and its iso-surface is ray-marched and shaded with `buildSandSurface()` /
`shadeSand()`. Single grains are never drawn on their own (the user asked for no loose flickering
grains: the held sand reads as one clump). On release every grain becomes one
particle with volume = cut volume / grain count. See `src/sim/sand/clump.rs` and
`shaders/common/sand_clump.glsl`.
Globals gained `G.detail` (origin texel xy, texel size, texels per side).

## Ownership (parallel work)

| Area | Owner | Files |
|---|---|---|
| Detail editing, relaxation, terrain rendering of the detail | detail agent | `src/sim/sand/detail_editing.rs`, `shaders/sim/sand_detail_*.comp` (except sync), `shaders/terrain/terrain.vert`, terrain normals / material hooks, `src/renderer/terrain_clipmap.rs`, footprints |
| Held clumps | clump agent | `src/sim/sand/clump.rs`, `shaders/common/sand_clump.glsl`, `shaders/sim/sand_clump*.comp`, `shaders/terrain/sand_clump.*`, `src/renderer/clump_draw.rs`; removes the old handful system |
| Particles | particle agent | `src/sim/sand/particles.rs`, `shaders/common/sand_particles.glsl`, `shaders/sim/sand_particle*.comp`, `shaders/terrain/sand_particle.*`, `src/renderer/particle_draw.rs` |

Shared files (`bindings.glsl`, `descriptors.rs`, `scene.rs`, `game.rs`, `tools.rs`, `terrain.frag`)
may be touched by every owner, but only with small, additive edits in clearly separated blocks.
