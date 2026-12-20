# Ground cover: soil, litter and branches

Under the palm grove the beach turns into packed grey-brown earth with humus, covered by what the
palms drop: dead leaflet strips, small leaves, whole dry fronds, twigs, sticks and branches, wood
chips, coconuts and pieces of their husks. Near the camera the litter is drawn as meshes lying on
the actual sand or soil; farther away it becomes colour on the ground. The player can pick pieces up
(E), carry and throw them, and the swash washes light litter away and leaves it in a wrack line.

| Part | Files |
|---|---|
| Ground map (CPU, per island) | `src/world/ground_cover/ground_rules.rs`, `ground_map.rs` |
| Litter kinds and meshes | `src/world/ground_cover/litter_kinds.rs`, `litter_mesh.rs`, `mesh_builder.rs`, `shaders/litter/litter_kinds.glsl` |
| Soil in the sand simulation | `shaders/common/soil_law.glsl`, `shaders/common/ground_soil.glsl`, `shaders/sim/sand_grid/soil_evolve.glsl`, edits in `sand_evolve.comp`, `sand_init.comp`, `sand_ground_soak.comp`, `sand_ground_seep.comp`, `relief_refine.comp` |
| Soil material | `shaders/terrain/soil_material.glsl` (via `buildSandSurface`), `shaders/common/ground_albedo.glsl` (GI clipmap, path tracer) |
| Litter on the GPU | `shaders/litter/*`, `src/renderer/litter/*` |
| Picking up and bodies | `src/world/ground_cover/{mod.rs, pick.rs, litter_bodies.rs, taken.rs}`, `src/physics/engine/litter.rs` |
| Settings | `GroundSettings` in `src/config.rs` (per quality), panel tab "Ground" |
| Bindings | 190-199, see `docs/swash_port.md` |

## Ground map

`GroundMap::bake(island, 1024)` samples `GroundRules` over the simulated domain (160 m, 16 cm
texels), in parallel rows, deterministic for a seed. Its inputs are the shared
`Island::grove_density(point)` and `Island::shore_distance(point)` (the flora port places the palms
with the same density, so the soil lies where the palms stand), plus noise, slope and height:

- **soil share**: where the grove is dense, minus a blotchy noise edge, only on gentle slopes, below
  dune crests and at least 7-12 m inland (nothing within `BARE_BEACH` of the waterline);
- **soil depth** (0-0.5 m): deeper where the soil share is high. Digging below it exposes sand;
- **canopy**: how closed the crowns are above (more humus, more leaflets);
- **palm nearness**: where trunks stand (fronds and coconuts fall within a crown radius);
- **litter channels**: fine (leaflets, leaves, chips), woody (twigs, branches, husks), fronds and
  coconuts. Litter spills a few metres beyond the grove edge (`SPILL_REACH`), and a thin drift of
  flotsam lies on the upper beach.

Texture layout: `uGroundMap` (soil, depth / 0.5 m, canopy, palms), `uLitterMap` (fine, woody,
fronds, coconuts).

**Fire fuel.** The litter channels are the fuel load of the ground for a future ground fire: fine
litter is the fast fuel that carries a creeping fire, woody litter and fronds the 1-h/10-h fuel
that keeps it burning, coconuts and husks smoulder. A fire port can read `uLitterMap` and the wash
map (washed ground holds less fuel, the wrack line more, and wet litter does not burn: the wetness
of each drawn piece is in its instance data), and burn it down by writing its own scale into the
density, the same way the wash does now.

## Soil in the sand simulation

The soil share of the surface is a tracer of the main sand grid: an r16f pair (`uSoil`/`iSoil`)
whose halves swap with the sand state (`PAIR_SAND_STATE`). `sand_init` fills both halves from the
ground map; `sand_evolve` moves it with the sand:

- **Transport by water**: each face flux is the sand flux (`sandWash`) times the erodibility of the
  cell it leaves (`soilErodibility`: 0.16 on full soil). Both sides of a face evaluate the same
  number, so the sand volume stays exact (the CPU mirror `soil_check.rs` tests this).
- **Mixing**: sand that arrives (by water or by sliding) mixes into a 2 cm surface layer
  (`soilMix`), returning the old value exactly when nothing arrives. Sand that leaves lays open the
  layer below: soil down to the depth of the ground map, sand below (`soilBelow`). Digging through
  thin soil therefore exposes sand; a heap of beach sand dumped on soil looks like sand.
- **Strength** (`soilStrength`): Culmann's wedge with the cohesion of soil (3 kPa dry, 8.5 kPa damp,
  1.5 kPa as mud) and a friction angle of 40 degrees (24 as mud): pit walls in soil stand steeper and
  higher; slides are 0.35 as fast; soil undermines less.
- **Water**: the recovery of the beach profile is scaled by the erodibility; soil drains and dries
  at 0.4 of the rate of sand, takes water in and gives it back at 0.3 (soak and seep, both sides of
  the exchange), and grows no wind ripples.
- **Fine relief**: prints keep their walls (`soilStrength` in `relief_refine`) and running water
  wipes them at 0.2 of the rate on sand (`soilWipeRate`), also in the wipe counter of the ground.

Switching soil off in the panel makes the law treat everything as sand (`soilEffect`); the tracer
keeps moving, so switching back restores the grove floor. `ground_query.glsl` is unchanged.

## Soil material

`applySoil` (in `buildSandSurface`) replaces the sand where the tracer says so, with a soft blotchy
edge (`soilCover`): grey-brown earth (0.25, 0.205, 0.16), humus patches (0.15, 0.115, 0.085) that
gather under the canopy, sand grains mixed in near the beach, crumbs and small clods in the normal,
no quartz glints, no ripples. Wet soil darkens to about half; soaked it becomes mud with a sheen
(roughness 0.93 dry, 0.75 damp, 0.38 mud). The GI clipmap and the reference path tracer use the mean
albedo of sand, soil and fine litter (`groundMeanAlbedo`).

## Litter

### Scatter

Every item is a pure function of its cell on one of three grids: 0.25 m (leaflets, leaves, chips),
0.6 m (twigs, husks) and 1.6 m (fronds, branches, coconuts), of the ground map, the wash map and the
density setting (`litterItem` in `shaders/litter/litter_common.glsl`). Each kind owns a fixed slice
of the cell's random number and uses as much of it as its amount on the ground; washing and wrack
make items appear and disappear without any other item changing kind. Nothing is stored per item.
An item taken into the hands is remembered by its key in an open addressing table uploaded with
every frame (`taken.rs`, `litterTaken`).

### Meshes

26 seeded procedural meshes (`litter_mesh.rs`): leaflet ribbons (folded, arched, twisted), small
curled leaves, wood chips, twigs and branches (tapered tubes with forks and broken ends), husk
pieces (curved shells), coconuts (egg with three ridges) and whole fronds (rachis with sheath and
30-34 pairs of drooping leaflets, some missing or broken). Under 60k vertices in total (a unit test keeps it so), uploaded once
(binding 198); collision hulls come from the same meshes.

### Passes per frame

1. `record_params` (start of the frame): GroundParams for every pass that reads it.
2. `litter_wash` (512^2): swash of a few cm faster than 0.15-0.8 m/s lifts litter (x of the wash
   map), weighted by the mobility of each kind; what is lifted is counted as afloat; along the upper
   limit of the swash (wet film here, dry sand uphill) the afloat litter is left as wrack (y). Washed
   ground under the palms fills again over about an hour.
3. `litter_cull` (layers 0-2 and the loose pieces): items within reach (draw distance x 1, 1.3, 2 for
   the three grids), not taken, not buried under new sand, in the view, appended to the instance list
   of their mesh; `litter_settle` clamps the indirect counts.
4. `litter_pick` (one workgroup): the view ray against the boxes of the items around the aimed
   ground point; the nearest within reach is read back two frames later.
5. `record_draw` (after the opaque pass, LOAD): 26 indirect draws, vertex pulling.

Stiff pieces lie on the plane through the ground under their ends; draped ones (leaflets, fronds)
follow the surface vertex by vertex. They are lit like the beach: sun through the heightfield and
rock shadows, `sunShadowVisibility(p, n)` for plants, GI or sky ambient, water above them; thin
leaves are two-sided with a little translucency. The terrain gets the contact shadow and occlusion
of the larger pieces (`litterContact`) and, beyond the reach of the meshes, patches of leaf colour
(`litterPatches`).

### Picking up

E with the reticle on a piece (and no rock nearer) inserts its key into the taken table, builds a
convex hull of its mesh at its scale, and puts a light body into the rock solver
(`Engine::put_light`, material `LITTER_WOOD` or `LITTER_NUT`, mass from the kind table, at least
30 g) where the piece lay, then hands it to the rock grip (`script_take`): carried and thrown like a
stone, and it floats (its density is far below that of water). At most `max_bodies` bodies live at a
time; beyond that the one that rested longest is frozen where it lies and drawn as a loose piece
(256 loose pieces at most, the oldest go first).

## Budget

RTX 5050 Laptop, 1080p, High (12 m): wash 0.02 ms; cull about 11k cells and some 2-4k instances
0.05-0.1 ms; pick and settle negligible; litter draws 0.1-0.2 ms (100-150k vertices under the
grove); terrain contact and patches 0.05-0.1 ms on grove pixels only (early out on bare map);
soil in the sand step a few percent of the sand evolve. About 0.3-0.4 ms in all; Low and Medium
shorten the draw distance and thin the litter.

## Known gaps

- The litter does not cast sun shadows on itself or on other litter; the terrain only gets the
  approximate contact shadow of the larger pieces. Once the flora port fills `sunShadowVisibility`,
  litter receives the shadow of the palms (litter.frag already multiplies it in).
- Washed litter does not travel: the wash map removes it where the swash runs and a global afloat
  count feeds the wrack line. Pieces that were picked up float as real bodies.
- Frozen loose pieces (beyond `max_bodies`) cannot be picked up again.
- Litter bodies do not print into the sand (the sand body maps follow rocks only).
- Very light pieces (a single leaflet) get a minimum body mass of 30 g.
