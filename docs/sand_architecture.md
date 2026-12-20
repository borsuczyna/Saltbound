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
| Clumps | held by the player, then landing | 128 x 128 cut surface, up to 49152 grains (= particles), two 64^3 density grids | SSBO 99 + `iClumpSurface` array (100/101) + SSBO 104 (density grids) |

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
4. `ClumpSystem::record` (clump agent): cut (emits the grains as HELD particles), carry, release.
5. `ParticleSystem` (particle agent): flight, sliding, residue, deposition via the deposit images.
6. `ClumpSystem::record_fields`: density grids of held and landing clumps (merged surface), hides
   the clump grains inside it from the particle renderer.
7. `sand_detail_sync.comp` RESOLVE: block means written back into T in place (lowering under
   standing water raises the water depth so the surface stays level), sync state updated.

Edits of the detail window may change heights freely; RESOLVE carries their volume into T.
Edits must respect bedrock (T.a) and should never create or destroy volume except through the
tools that are meant to (legacy deposit from inventory).

## Shared GLSL API

- `shaders/common/sand_detail.glsl`: window addressing (`detailTexelAt`, `detailSlot`,
  `detailTexelToWorld`, `detailTexelInWindow`, `detailCellInWindow`, `detailWeight`) and the ONE
  surface query everyone uses: `sandSurfaceHeight(xz)`, `sandSurfaceSlope(xz)`,
  `sandSurfaceNormal(xz)`, `sandDetailAux(xz)`.
- `shaders/common/sand_particles.glsl`: `SandParticle` (4 vec4: position, velocity, extra, tag),
  control block, states, `sandParticleSunVisibility()` (all loose sand, held clumps included).
- `shaders/common/sand_clump.glsl`: `SandClump`, the clump tag helpers, the density grid.
- `shaders/terrain/sand_loose_material.glsl`: the loose sand material shared by the clump surface
  and the particle impostors.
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
- Rock collision uses the real rock field (`rock_field.glsl`: `rockDistanceListed` /
  `rockInstanceNormal` over the world grid), so particles slide on every rock, moved ones too.
- Deposits only through `shaders/common/sand_deposit.glsl` (cubic B-spline footprint on the
  detail grid, bilinear on the coarse grid, integer shares so volume is exact).
- Lighting: per-particle terms in binding 109 (also flags particles buried under the layer, which
  are not drawn); the sun-space opacity map (binding 107) is what `sandParticleSunVisibility()`
  reads, for terrain and for the particles themselves.
- HELD particles (grains of a held clump) are kept alive and in the shadow map, but are not
  simulated, lit or drawn; the clump system moves them and releases them by flipping the state.
- Debug: `P` drops a 35 x 8 cm disc at the reticle; presets `pour_sand_fall`, `pour_sand`,
  `pour_rock_early`, `pour_rock_flow`, `pour_rock_rest`; `tools/pour_series.sh` renders a time
  series of one preset into a contact sheet.

## Bindings

90-101 and 104 are used (see `shaders/common/bindings.glsl`, `src/vulkan/descriptors.rs`). 102-109 are
reserved for the sand system: 102-103 detail agent, 104-105 clump agent, 106-109 particle agent.

## Held sand (clump agent)

Design requested by the user: the held sand is neither a rigid block nor loose balls, and once
released it is still that ball, but it behaves 100% like particles. Clump and particles are ONE
lifecycle:

- Cut: always round (disc in dry sand, taller cylinder in wet sand), one frame, exact removed
  volume, changed detail tiles marked active. The cut volume is emitted at once as N particles in
  state HELD (volume = cut volume / N, moisture and material anchor of the spot each came from),
  tagged with the clump (`SandParticle.tag`: slot + 1, grain index, anchor flag, cut serial).
- Held: the particle system keeps HELD particles alive (compaction, sun-space shadow map) but gives
  them no physics; `sand_clump_grains.comp` springs them into a lumpy ball at the hold point. The
  ball is the cut rolled up: its top surface becomes the skin (equal-area disc -> sphere mapping),
  deeper sand goes deeper (equal-volume shells), so the material stays coherent.
- Release: HELD -> FLYING, keeping position and velocity. Nothing is copied or re-emitted; fall,
  impact, spreading, rock sliding, residue and the exact deposit are the particle system's.
- Look: grains of a clump (held, flying or sliding) are splatted every frame into a 64^3 grid of
  solid volume fraction and material anchor, fitted around them (the voxel grows as they spread,
  up to 2.5 cm). Its iso-surface is ray-marched and shaded with the loose sand material; grains
  inside it are flagged "not drawn" for the impostor renderer, so only grains that break away
  from the mass show as particles. At the release frame nothing changes visually; the mass then
  falls, squashes and spreads, and thins out into impostors and the deposited heightfield.
- The clump slot is freed when none of its grains is flying or sliding (residue on rock stays a
  particle speckle). Two field slots alternate, so a new grab does not take the grid away from
  sand that is still landing.
- Volume check: `SALTBOUND_SAND_AUDIT=1` prints cut / emitted / deposited / alive volume after
  every screenshot.

See `src/sim/sand/clump.rs` and `shaders/common/sand_clump.glsl`.
Globals gained `G.detail` (origin texel xy, texel size, texels per side).

## Ownership (parallel work)

| Area | Owner | Files |
|---|---|---|
| Detail editing, relaxation, terrain rendering of the detail | detail agent | `src/sim/sand/detail_editing.rs`, `shaders/sim/sand_detail_*.comp` (except sync), `shaders/terrain/terrain.vert`, terrain normals / material hooks, `src/renderer/terrain_clipmap.rs`, footprints |
| Held clumps | clump agent | `src/sim/sand/clump.rs`, `shaders/common/sand_clump.glsl`, `shaders/sim/sand_clump*.comp`, `shaders/terrain/sand_clump_*`, `shaders/terrain/sand_loose_material.glsl`, `src/renderer/clump_draw.rs` |
| Particles | particle agent | `src/sim/sand/particles.rs`, `shaders/common/sand_particles.glsl`, `shaders/sim/sand_particle*.comp`, `shaders/terrain/sand_particle.*`, `src/renderer/particle_draw.rs` |

Shared files (`bindings.glsl`, `descriptors.rs`, `scene.rs`, `game.rs`, `tools.rs`, `terrain.frag`)
may be touched by every owner, but only with small, additive edits in clearly separated blocks.

## Detail editing (detail agent)

Files: `src/sim/sand/detail_editing.rs` (orchestration), `detail_stamps.rs` (stamp shapes, boxes,
tool routing), `footsteps.rs` (gait), `detail_relaxation.rs`, `detail_resources.rs`,
`shaders/common/sand_detail_editing.glsl` (shared contract), `shaders/sim/sand_detail_stamp.comp`,
`sand_detail_tiles.comp`, `sand_detail_relax.comp`, `sand_detail_shapes.glsl`, rendering hooks in
`shaders/terrain/sand_detail_surface.glsl`. Scripted close-ups: `src/sand_script.rs`, presets
`footprints_close`, `footprints_damp`, `tools_close`.

- Tools: Shift+LMB dig, RMB deposit, MMB push edit the detail grid when the brush lies inside the
  window interior (`detail_stamps::detail_handles_tool`); the coarse `sand_tool.comp` is skipped
  then. Dig = flat cylinder, texels cut fully or not at all (clean steep walls); deposit = dome
  1.35x the brush radius; push = cut plus a berm wrapping the front and sides. Inventory volumes
  go through `uCnt.c[0]` / `c[1]` exactly as before. Under standing water RESOLVE refills the void.
- Stamps that move sand run MEASURE (fixed point sums) then APPLY (normalised redistribution), so
  footprint rims, berms and rock rims conserve volume exactly.
- Footprints: heel, lateral band, ball and five toes, 25 cm, alternating feet with toe-out and
  speed-dependent stride; 2.6 cm deep in dry sand, 1.2 cm damp, 0.7 cm submerged; displaced sand
  forms the rim. `SandFrame.player_walking` gates them (not flying, swimming or airborne).
- Aux channels: r fresh moisture (accumulates with dig depth), g compaction, b loose; any of them
  suppresses the procedural ripples / pocks. a is still reserved.
- Relaxation: in place on disjoint texel pairs, 4 directions x 2 parities per sweep, 2 sweeps per
  frame, indirect dispatch over the active 16 x 16 tile list. Critical slope 33 degrees dry,
  70 degrees damp or compacted (pair strength = stronger side), ~30 degrees under water.
  Inside the window interior the coarse `sand_avalanche.comp` no longer exchanges sand between
  cells (it would smear crisp walls through the sync).
- Activity (binding 102, r32ui, 2T x T for T tiles per side): left half = relaxation countdown,
  right half = "edited" flag the terrain shader uses to skip the fine shadow march and cavity
  occlusion on untouched sand. **Anyone who changes detail heights (clumps, particles) should call
  `sandDetailMarkActive(globalTexel, STAMP_ACTIVE_FRAMES)` from `sand_detail_editing.glsl`** (once
  per workgroup with `sandDetailMarkBlockActive` is enough), otherwise the change is neither
  relaxed nor rendered with detail shadows.
- Work buffer (binding 103): indirect args, stamp scratch, tile list. The descriptor pool now
  allows 16 storage buffers per set.
- Rendering: detail normals blended into `SandField.baseSlope`, `SandField.reliefScale`, extra
  moisture, cavity occlusion, and a 16-step sun march over the detail heights before the coarse
  march (`terrainSunShadowFrom`). Finest clipmap spacing is one detail texel (1.3 cm on ultra);
  vertices farther out box-filter the detail by a camera-distance rule (crack free).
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

Rocks in the sand detail (`src/world/rocks/{interaction,dynamics,handling,collision_shape,sand_contact}.rs`,
`shaders/sim/sand_detail_rock_contact.glsl`, stamp kinds 5 and 6 in `sand_detail_stamp.comp`):
- Resting contact (kind 5): every resting rock inside the window interior is stamped once per
  window placement (4 per frame at most): a moat hugging its outline from `rockDistance`, sand
  piled against the foot and a broad apron, as a target relative to the undisturbed surface
  (idempotent, volume conserving), compacted, and wet where the rock is wet.
- Rock body (kind 6): the rock's body, lowered by a sink, displaces the sand inside it into a rim
  (biased ahead of the motion when ploughing); integer accounting, ejecta of impacts become
  particles with exact volume. A CONTACT pass first finds how deep the body reaches into the
  detail surface (`SLOT_CONTACT`) and lowers a hovering body onto it (at most 4 cm): the CPU rests
  rocks on the coarse heightfield, the trace must not depend on that difference.
- Every frame a moving or dragged rock touches the sand it emits a kind 6 imprint at its pose:
  impact craters (sink from the impact energy and 55 kPa bearing resistance, ejecta above
  2.5 m/s), touches (2 mm), furrows up to 5 mm with the sand ploughed ahead, the lift hole when a
  resting rock is picked up and the settling dent when it comes to rest.
- Lifting: E grabs the rock under the reticle within 2.6 m if it is under 30 kg (else a "too
  heavy" hint in the window title); it is carried in front of the camera and cannot pass through
  the sand (dragged over it, leaving its track). Releasing E throws it with 60 J plus the hand's
  velocity. CPU rigid bodies (`dynamics.rs`): 72-point collision cloud per archetype, 4 substeps,
  sequential impulses against the heightfield mirror and other rocks, plastic sand (no rebound
  above 0.1 m/s), rolling / ploughing resistance by looseness, buoyancy and drag in water.
- Presets: `rock_throw_crater`, `rock_roll_track`, `rock_contact_rest` (`src/rock_script.rs`).
