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
| Main sand grid | whole 160 m domain | cell = 160 m / N (7.8 cm at N = 2048) | `R32_SAND` pair, `RGBA16_SAND_STATE` pair, tiles (binding 159), see `docs/swash_port.md` |
| Fine relief | 26.7 m window around the visitor (13.3 m when N < 1536) | texel = 160 m / 24576 = 6.5 mm | binding 160/161 r32f with 4 mips, offset over the B-spline of the main grid; tiles 162, fresh 163, bank 164 |
| Sand in transit | a quarter of the domain around the visitor | main grid cells | binding 165, two halves (read / write) |
| Particles | anywhere | one particle = a small sand volume | SSBO binding 97 + control block 98 |
| Clumps | held by the player, then landing | 128 x 128 cut surface, up to 49152 grains (= particles), two 64^3 density grids | SSBO 99 + `iClumpSurface` array (100/101) + SSBO 104 (density grids) |

The fine relief is the port of swash `DetailField.ts` / `detail.wgsl` (`src/sim/sand_relief/`,
`shaders/sim/sand_relief/`). It is a height *offset* over the spline surface of the main grid, so
its volume is zero where nothing happened and every change is volume-exact: the main grid carries
the volume, the relief only the shape below one cell. The window is toroidal (texel t lives at slot
t mod texels) and moves by whole 32 x 32 tiles; tiles that leave go into a bank and come back as
they were, less what the waves wiped meanwhile. Only tiles where something happens are worked on
(a tool, a body, sand the main grid handed over, running water, a trail behind a stone).

Bodies near the window centre cut their exact print through the fine body map
(`RGBA16_BODIES_FINE`, `sand_body_fine.comp`); the sand they cut goes to the main grid as sand in
transit (swash `EXCESS`, `onward`, `lands`, `offFlank`, Vesic packing). Fast bodies are drawn at
several places along their way in both body maps (sweeps), so a thrown stone prints at every bounce.

Both body maps keep what they hold (`src/sim/sand_grid/body_regions.rs`): a texel is a pure
function of the rock instances on the GPU, the sweeps and the undisturbed beach, so only the area
of a rock whose GPU data changed (old place and new place) or that is drawn along its way (this
step and the last) is drawn again, as rectangles (push constants p0 = first texel, size). A reset,
the rocks switched on or off, or a frame that was planned but not recorded redraw a whole map.
The fine body map wraps around like the relief (world texel t at t mod its size, read with
`reliefUnderside` / `reliefFixedTop` / `reliefLowestUnderside(xz)` in `relief_common.glsl`), so a
moving window only draws the strips it moved over. Rocks lying still cost nothing per step.

## Frame order (`src/sim/solver.rs`)

1. Water (swash Stelling & Duinmeijer solver, surf, rim).
2. Transit clear (the half written in this step), then the main grid: wide body map with sweeps
   (where rocks changed),
   ground water soak, tool touch, scan / list, evolve (tools, wash, slide, transit, hand-over of
   hidden tool shapes and slid sand to the relief), seepage.
3. `ClumpSystem::record`: cut (through the change images), carry, release.
4. `ParticleSystem::record`: launches (debug pour, crater sand), flight, sliding, residue, and the
   apply pass of the change images: grains and cuts change the main grid and hand their texels to
   the fine relief in the same frame.
5. `SandRelief::record`: fine body map (strips the window moved over, changed rocks), save /
   restore / store of the tiles the window moved over, announce (pebble trails), pick, refine and
   store (indirect). GPU profiler stages `sand/fine_relief/body_map`, `window`, `pick`, `refine`,
   `store`.
6. `ClumpSystem::record_fields`: density grids of held and landing clumps.

The tools, the foot prints and the crater hollows are one queue (`sand_grid::tools`, swash
`Tools.ts`, 16 operations per step) that acts on the main grid and the fine relief alike.

## Shared GLSL API

- `shaders/common/sand_relief.glsl` (swash `sample.wgsl`): the ONE surface query everyone uses,
  `sandSurfaceHeight(xz)`, `sandSurfaceSlope(xz)`, `sandSurfaceNormal(xz)`, `sandSurface(xz, pixel)`
  (B-spline of the main grid plus the faded relief), and `sandMainSurface(xz)` without the relief.
- `shaders/common/ground_query.glsl`: the probes' ground queries (signatures unchanged).
- `shaders/common/sand_particles.glsl`: `SandParticle` (4 vec4: position, velocity, extra, tag),
  control block, states, `sandParticleSunVisibility()` (all loose sand, held clumps included).
- `shaders/common/sand_clump.glsl`: `SandClump`, the clump tag helpers, the density grid, the laws
  of sand in hand.
- `shaders/terrain/sand_loose_material.glsl`, `shaders/terrain/sand_shading.glsl`: the one sand
  material for terrain, clumps and particles; `shaders/terrain/sand_relief_surface.glsl`: the
  relief's normals, cavity occlusion and sun shadow for the terrain.
- Changes of the ground by grains and cuts: `shaders/common/sand_deposit.glsl`,
  `sandChangeAt(texel, steps)` in units of 1e-6 m over one relief texel, accumulated with
  `imageAtomicAdd` into `iSandCellChange` (binding 96, main grid cells) and, for cells inside the
  window, `iSandFineChange` (binding 95, relief texel slots). The particle system's apply pass adds
  them to the main grid and hands the fine part to the relief, which takes it over and clears it.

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
- Deposits only through `shaders/common/sand_deposit.glsl` (B-spline footprint on the relief
  texels, applied to the main grid and handed to the relief, integer shares so volume is exact).
- Lighting: per-particle terms in binding 109 (also flags particles buried under the layer, which
  are not drawn); the sun-space opacity map (binding 107) is what `sandParticleSunVisibility()`
  reads, for terrain and for the particles themselves.
- HELD particles (grains of a held clump) are kept alive and in the shadow map, but are not
  simulated, lit or drawn; the clump system moves them and releases them by flipping the state.
- Debug: `P` drops a 35 x 8 cm disc at the reticle; presets `pour_sand_fall`, `pour_sand`,
  `pour_rock_early`, `pour_rock_flow`, `pour_rock_rest`; `tools/pour_series.sh` renders a time
  series of one preset into a contact sheet.

## Bindings

95 / 96 change images (210 the soil of the laid sand), 97-101 and 104 particles and clumps, 106-109 particle buffers, 150-159 the
simulation core, 160-165 the fine relief and the transit grid (see `shaders/common/bindings.glsl`,
`src/vulkan/descriptors.rs`, `docs/swash_port.md`).

## Held sand (clump agent)

Design requested by the user: the held sand is neither a rigid block nor loose balls, and once
released it is still that ball, but it behaves 100% like particles. Clump and particles are ONE
lifecycle:

- Cut: always round, one frame, exact removed volume through the change images, walls that run out
  smoothly (`sandClumpCutDepthShare`): over the whole radius in dry sand, a bowl that stands at the
  dry angle of repose (34 degrees at its steepest), over a third of it where the sand holds together
  (a flat-bottomed disc, a taller cylinder in wet sand). It holds no more than hands do (swash
  `law.ts`, the volume counted with the wall): a scoop of two hands of dry sand, 2.5 l at most (2.3 l
  at the default brush, a hole as wide as a damp one; swash's one hand closes on 0.3 l), or damp sand
  (moisture from 0.08) for a ball of 12 cm. Nothing is cut where the roots of a tree hold the sand
  (see "Root plates"). The cut also updates the soil tracer (`sand_particle_deposit.comp`): the layer
  below is laid open, and every grain carries the soil share of the layer it was cut from, which it
  lays down where it lands (`docs/swash_port.md`, "Soil carried by dug sand"). The cut volume is emitted at once as N particles in
  state HELD (volume = cut volume / N, moisture and material anchor of the spot each came from),
  tagged with the clump (`SandParticle.tag`: slot + 1, grain index, anchor flag, cut serial).
- Held: the particle system keeps HELD particles alive (compaction, sun-space shadow map) but gives
  them no physics; `sand_clump_grains.comp` springs them into a lumpy ball at the hold point. The
  ball is the cut rolled up: its top surface becomes the skin (equal-area disc -> sphere mapping),
  deeper sand goes deeper (equal-volume shells), so the material stays coherent.
- A dry scoop runs out between the fingers while held, at Beverloo's 77 g/s (16 mm gap): a full
  scoop pours for about 45 s.
- Release: HELD -> FLYING; the handful fans out as it leaves the hand (swash `SandFlight.launch`:
  dry +-0.5 rad and 45 % speed spread, damp +-0.25 rad and 25 %, a push all around when let fall).
  Nothing is copied or re-emitted; fall, impact, spreading, rock sliding, residue and the exact
  deposit are the particle system's.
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
`G.detail` holds the fine relief window: centre x, z, size (m), texels per side.

## Ownership (parallel work)

| Area | Owner | Files |
|---|---|---|
| Main grid, fine relief, tools, prints | sim | `src/sim/sand_grid/`, `src/sim/sand_relief/`, `shaders/sim/sand_grid/`, `shaders/sim/sand_relief/`, `src/sim/sand/footsteps.rs`, `src/sim/sand/craters.rs` |
| Held clumps | clump agent | `src/sim/sand/clump.rs`, `shaders/common/sand_clump.glsl`, `shaders/sim/sand_clump*.comp`, `shaders/terrain/sand_clump_*`, `shaders/terrain/sand_loose_material.glsl`, `src/renderer/clump_draw.rs` |
| Particles | particle agent | `src/sim/sand/particles.rs`, `shaders/common/sand_particles.glsl`, `shaders/sim/sand_particle*.comp`, `shaders/terrain/sand_particle.*`, `src/renderer/particle_draw.rs` |

Shared files (`bindings.glsl`, `descriptors.rs`, `scene.rs`, `game.rs`, `tools.rs`, `terrain.frag`)
may be touched by every owner, but only with small, additive edits in clearly separated blocks.

## Tools, prints and wash

- Tools (Shift+LMB dig, RMB deposit, MMB push) are operations of the queue: dig and pour lay
  their exact volume out with a soft (1 - x^2)^2 brush over 1.3 tool radii, the furrow of the
  push spreads its banks over three radii; the slide of the sand settles hollows and heaps at the
  angle the sand stands. Inventory volumes go through `uCnt.c[0]` / `c[1]` exactly as stored.
- Foot prints: swash `Steps.ts` gait (step length 0.72 m at a stroll, 1.5 m at a run), FOOT
  stamps 27 cm long, depth (0.013 + 0.008 run)(0.6 + 0.4 weight) press, none in water deeper
  than 4 cm or on a stone.
- Craters: a heavy impact (`physics::events::Crater`) takes its volume out in six hollows around
  the print (more in front) and throws the same volume as grains (`sim::sand::craters`).
- Root plates (`src/sim/sand_grid/roots.rs`, `shaders/common/sand_roots.glsl`): no digging under
  the trees. Every palm and young palm holds the sand around its foot: fully within its foot
  radius plus 0.35 m (palms; young palms 0.2 m), running out smoothly over another 0.5 / 0.35 m.
  Shrubs and grass have no plate: the tools dig under them, and dug out they fall apart into
  pieces (`docs/flora.md`, Interaction). The plates are
  drawn on the CPU at every planting into a 1024^2 hold map (`R32_ROOTS`, 16 cm texels, uploaded by
  `Renderer::set_root_map`). The spade takes nothing there (`sandOpDelta`), the push fades with
  the strongest hold under its dent (`sand_touch.comp`, the whole dent so it stays volume-neutral),
  the hands cut nothing (`carveTexel`), craters throw out less (`craters::held_by_roots`, on the CPU
  copy), and the sand law makes held sand stand rigid from half the hold on, slide slower below it,
  and wash away at 5 % (`sandRootStrength`, `rootErodibility` in sand_evolve and relief_refine).
  Sand heaped more than 2-10 cm above the undisturbed surface (RG32_ORIGIN) is not held: it can be
  dug and slides as loose sand. What is taken is booked as stored, so the volume stays exact.
- Running water wipes the relief (swash `sandsim_wipe`, curvature diffusion and decay; banked
  tiles lose what the ground's wipe counter gained while they were away) and levels the main
  grid with its bed load; both follow the Levelling slider.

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
  of an r16f distance atlas (512 x 256 x 128, local box [-1, 1]^3, `rock_bake.comp`). Right after,
  `rock_surface_bake.comp` stores per archetype and wetness texel the local surface point seen from
  the centre and its normal (binding 215, `rock_surface.glsl`), so no pass marches for them per frame.
- Up to 64 instances: archetype + quaternion + uniform scale + material parameters
  (`RockInstance`, 64 B). Placement is deterministic (`placement.rs`): composed groups for the
  presets plus a power-law scatter, embedded 10-30 % of their height in the sand.
- Sand bowls: when the terrain is built the moat and the raised rim are stamped into the sand
  around every rock, volume conserving (`sand_bed.rs`), so the sand systems see ordinary sand.
- Drawing: one proxy box per instance (`rock_field.vert`, 36 vertices, no buffers), sphere
  traced in `rock_field.frag`, which writes the exact depth.

Frame order (`src/renderer/frame.rs`):
1. `rocks_prepare` (before the sim): upload of pending instances, one-time bakes, world / sun
   acceleration grids (`rock_grid.comp`, every frame), the solid map (`solid_map.comp`) only when
   a rock moved, started or stopped counting as moving, or after a replacement or terrain reset
   (`src/renderer/rocks/pose_changes.rs` compares each upload with the previous one).
2. sim (unchanged).
3. `rocks_wetness` (after the sim): per-instance octahedral wetness maps follow the water
   (`rock_wetness.comp`, from the baked surface points): wet below the water surface plus run-up,
   drying with tau = 14 s.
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
126 / 127 wetness atlas, 215 baked surface (local point + normal per archetype and wetness
texel, `rock_surface.glsl`). 128-129 are reserved. The Globals UBO is unchanged (`G.rock.w` = enabled).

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

Rocks print into the sand through the body maps of the main grid and the fine relief (see
`docs/swash_port.md`); the old stamp kinds 5 and 6 of the detail window are gone.
