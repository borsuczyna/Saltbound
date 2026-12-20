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

## Particles (`src/sim/sand/particles.rs`)

- Pool: survivors are compacted every frame into slots `[0, alive)`, so `emitHead == alive` and
  every pass (splat, simulate, gather, light, both deposits) is an indirect dispatch sized by the
  previous pass; with nothing alive the system costs a handful of empty dispatches.
  Emitters call `sandParticleAllocate/Emit` and must be recorded before `ParticleSystem::record`.
- States: FLYING (gravity, air drag, water drag + buoyancy) -> SLIDING (shallow granular layer)
  -> deposited, or RESIDUE (thin speckle left on rock, capped at capacity / 32).
- Layer (binding 108): sliding and residue particles splat their volume into a hashed 1.2 cm XZ
  grid; the thickness gives the pressure gradient (-g grad h, Savage-Hutter style) that spreads a
  landed mass into a sheet, and flying particles land on top of it. Rock rivulets come from an
  anisotropic noise channel field; friction is Coulomb with static sticking, reduced for 0.12 s
  after an impact (fluidised, freshly landed sand), with rough patches that keep residue.
- Rock collision duplicates the ellipsoid union of `rock_geometry.glsl` (`ptRock`) in
  `sand_particle_surface.glsl`: both must change together.
- Deposits only through `shaders/common/sand_deposit.glsl` (cubic B-spline footprint on the
  detail grid, bilinear on the coarse grid, integer shares so volume is exact).
- Lighting: per-particle terms in binding 109 (also flags particles buried under the layer, which
  are not drawn); the sun-space opacity map (binding 107) is what `sandParticleSunVisibility()`
  reads, for terrain and for the particles themselves.
- Debug: `P` drops a 35 x 8 cm disc at the reticle; presets `pour_sand_fall`, `pour_sand`,
  `pour_rock_early`, `pour_rock_flow`, `pour_rock_rest`; `tools/pour_series.sh` renders a time
  series of one preset into a contact sheet.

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
