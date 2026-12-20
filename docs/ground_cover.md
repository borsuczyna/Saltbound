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
| Forest floor scans | `assets/ground/*` (CC0, `LICENSES.md`), `tools/ground_textures.py`, `src/renderer/litter/floor/*`, `shaders/terrain/floor/*`, `shaders/common/floor_palette.glsl` |
| Litter on the GPU | `shaders/litter/*`, `src/renderer/litter/*` |
| Picking up and bodies | `src/world/ground_cover/{mod.rs, pick.rs, litter_bodies.rs, litter_shapes.rs, taken.rs}`, `src/physics/engine/litter.rs`, `src/physics/capsule_shape.rs` |
| Branches as bodies | `src/world/ground_cover/branch_field.rs`, `shaders/litter/litter_wake.comp` |
| Pieces of plants that fell apart | `src/world/ground_cover/{plant_pieces.rs, plant_debris.rs}` (see `docs/flora.md`, Interaction) |
| Settings | `GroundSettings` in `src/config.rs` (per quality), panel tab "Ground" |
| Bindings | 190-201, see `docs/swash_port.md` |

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
- **Mixing**: sand that arrives (by water, by sliding, from the hands, as grains or as transit)
  mixes into a 2 cm surface layer by mass with the soil share it carries (`soilMix`, `soilLaid` in
  `soil_layers.glsl`), returning the old value exactly when nothing arrives. Sand that leaves lays
  open the layer below (`soilUnder`): above the undisturbed surface a heap of what its surface shows,
  below it soil down to the depth of the ground map, sand below (`soilBelow`). Digging through thin
  soil therefore exposes sand; a heap of beach sand dumped on soil looks like sand, and a heap of dug
  soil dumped on the beach is soil, bare (no litter or grass grows on it), until it is dug or washed
  down to the beach (see "Soil carried by dug sand" in `docs/swash_port.md`).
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
edge (`soilCover`). Two materials are mixed by the texture strength of the Ground panel: the
photographed forest floor below (strength 1, the default) and the procedural soil (strength 0):
grey-brown earth (0.25, 0.205, 0.16), humus patches (0.15, 0.115, 0.085) that
gather under the canopy, sand grains mixed in near the beach, crumbs and small clods in the normal,
no quartz glints, no ripples. Wet soil darkens to about half; soaked it becomes mud with a sheen
(roughness 0.93 dry, 0.75 damp, 0.38 mud). The GI clipmap and the reference path tracer use the mean
albedo of sand, soil and fine litter (`groundMeanAlbedo`), with the scan palette mixed in by the
texture strength.

## Forest floor scans

Three CC0 photogrammetry scans (`assets/ground/LICENSES.md`), 2048^2 each, repacked by
`tools/ground_textures.py` into `albedo.jpg`, `normal.jpg` and `surface.jpg` (height, roughness,
occlusion), 21.5 MB in the repository:

| Layer | Scan | Repeat | Relief | Where |
|---|---|---|---|---|
| 0 humus | ambientCG Ground023 (humus, scattered dead leaves, twigs) | 2 m | 1.8 cm | the soil of the grove |
| 1 litter | Poly Haven forest_leaves_04 (dense dry leaves, twigs, dead grass) | 1.5 m | 3.5 cm | wherever the ground map lays litter, on soil and sand |
| 2 sandy | Poly Haven park_dirt (sandy soil, small leaves) | 3 m | 1.2 cm | soil near the beach and between the humus patches |

**Loading** (`src/renderer/litter/floor`, about 0.5 s at startup in parallel): the JPEGs are
decoded with `jpeg-decoder`, the mip chain is filtered on the CPU (colour in linear light, the mean
normal of each texel is renormalised and the spread it lost widens the roughness, Toksvig), every
level is block compressed (`block_compress.rs`: BC3 sRGB colour + height, BC5 normal, BC5 roughness +
occlusion; box endpoints with a least squares refit) and uploaded as one layer of three 2D arrays,
about 50 MB of VRAM with mips. The mean of each scan (colour, height, roughness, occlusion), its
repeat and its relief go to the shaders in `GroundParams.floorLayers`.

**Grading** (`floor_palette.glsl`, `floor_textures.glsl`): leaves still green in a photograph dry to
straw, then the mean of each scan moves to the island palette of the reference footage (grey-brown
humus 0.195/0.152/0.113, straw-grey litter 0.33/0.255/0.17, sandy soil 0.33/0.268/0.198, linear) and
every texel keeps its brightness and part of its hue relative to that mean. The roughness of each
scan is a dry base (0.92, 0.82, 0.9) plus the deviation of the photographed roughness.

**Blending** (`floor_material.glsl`, per terrain pixel):

- The ground map gives the shares: soil cover (`soilCover` of the soil tracer), humus patches,
  the sandy share (`floorSandyShare`: little soil left, between humus patches) and the amount of
  litter (`floorLitterAmount`: fine litter, some woody litter and canopy, minus the wash, plus the
  wrack, times the litter density).
- Layers cover each other by height (`floorHeightOpacity`): a layer shows above the threshold
  `1 - amount` of its height map, so a thin soil cover shows only its clods with sand in the hollows
  and a little litter only its highest leaves; humus and sandy soil join by height too
  (`floorHeightShare`). Seams widen with the pixel footprint, so nothing aliases far away. The litter
  is fetched first; where it covers everything the soil below is not fetched.
- Repetition: every fetch is two fetches of the same scan (the second turned by 2.2 rad, 1.27 times
  larger, shifted), joined by height along a noise mask about two repeats across; outside the
  narrow seams of the mask only one of them is fetched.
- Steep ground (the walls of pits): triplanar mapping (`floor_tiling.glsl`). Besides from above, the
  scan is fetched from the side along x and along z, u along the world axis, v the height of the
  visible surface (main grid plus fine relief, `floorSurfaceHeight`), weighted by the fourth power
  of the normal's components less 0.02 (side projections from a slope of 0.41, the one from above
  gone beyond 70 degrees). The axes are fixed, so nothing turns or smears where the walls curve.
- Dug and buried litter (`floorLitterLeft`): the litter lay on the undisturbed ground
  (`uRestHeight`), so it fades out where the visible surface lies 2-5 cm below it (it went with the
  sand) or 0.8-3 cm above it (buried). A pit in the litter shows the sand, or the soil the tracer says
  it was dug into; the soil tracer follows the hands' cuts too (see `docs/sand_architecture.md`).
- Parallax occlusion within 3.5-7 m (`floor_parallax.glsl`): 4-9 steps into the height of the
  dominant layer (the litter where it is dense, otherwise the soil) and a linear refinement; every
  scan is fetched where the ray meets it. Off on Low; it fades out on slopes of 0.2-0.4, before the
  side projections join.
- Wet: soil darkens to 0.52, soaked it turns to mud (0.8 darker, roughness 0.38) and water stands
  in the hollows of its height map (roughness 0.1, a flat mirror through the film weight of the
  sand); wet leaves darken to 0.58 and turn glossier. The swash film keeps its own roughness.
- Far away (55-75 m) the scans fade into their means; beyond that no fetches.
- Normals, roughness and occlusion feed `shadeSand` like those of the sand (sun, sky or GI ambient,
  speculars); the GI albedo (`groundMeanAlbedo`) uses the same palette and litter share.

**Litter meshes** (`litter_material.glsl`): leaflets, fronds and small leaves take their colour from
a spot of the litter scan picked by the seed of the piece (its mip 6, a few cm: the colour of one
leaf there, graded like the ground) and their mottling from the full scan laid along the piece, mixed
with their procedural palm colours by the texture strength. The far litter patches take the scan
palette and are fewer, since the scan already shows the litter there.

**Ground panel**: texture strength (0 procedural soil .. 1 scans), tiling scale (size of a repeat,
also scales the relief), parallax near the camera.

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

26 seeded procedural meshes of the scatter (`litter_mesh.rs`): leaflet ribbons (folded, arched,
twisted), small curled leaves, wood chips, twigs and branches (tapered tubes with forks and broken
ends), husk pieces (curved shells), coconuts (egg with three ridges) and whole fronds (rachis with
sheath and 30-34 pairs of drooping leaflets, some missing or broken), under 60k vertices (a unit test
keeps it so). After them come the pieces of plants that fell apart, which are never scattered: 59
sprigs (a stem of a shrub with its leaves, in the shrub's model space, `plant_pieces.rs`) and 4 tufts
of grass blades; 89 meshes, under 100k vertices in all, uploaded once (binding 198). Bodies take their
shapes from the same meshes (`litter_shapes.rs`): twigs and branches keep the segments of their wood
(three along the tube and one along a side shoot, drawn in at the cut ends) and become a compound of
capsules weighing their dry wood (600 kg/m^3); everything else is the convex hull of its mesh (thin
blades thickened), built once per mesh and rescaled per body.

### Passes per frame

1. `record_params` (start of the frame): GroundParams for every pass that reads it.
2. `litter_wash` (512^2): swash of a few cm faster than 0.15-0.8 m/s lifts litter (x of the wash
   map), weighted by the mobility of each kind; what is lifted is counted as afloat; along the upper
   limit of the swash (wet film here, dry sand uphill) the afloat litter is left as wrack (y). Washed
   ground under the palms fills again over about an hour.
3. `litter_cull` (layers 0-2 and the loose pieces): items within reach (draw distance x 1, 1.3, 2 for
   the three grids), not taken, not buried under new sand, in the view, appended to the instance list
   of their mesh (four vec4 each); stiff pieces whose ground was dug away are reported (see "Dug from
   under"); `litter_settle` clamps the indirect counts.
4. `litter_wake` (the large grid within 25 m of the eye): branches not taken yet, with their pose
   on the ground, up to 24 a frame (see "Branches").
5. `litter_pick` (one workgroup): the view ray against the boxes of the items around the aimed
   ground point; the nearest within reach is read back two frames later.
6. `record_draw` (after the opaque pass, LOAD): 89 indirect draws, vertex pulling.

Every piece lies on the plane of its supports (`litter_support.glsl`): along each of its axes it
bridges a dip from end to end, and over a hump it lies on the middle and on the side that tilts it
least, so a piece whose end lost its ground stays level on the rest. Stiff pieces are rigid on that
plane. Draped ones (leaflets, fronds) also sag gently into the dips under them, vertex by vertex in
litter.vert: they follow the ground where it lies close under the plane, never pass through it,
and sag at most 1.5 cm (leaflets) or 5 cm (fronds) below the plane: a frond over a dug hole keeps
its shape instead of folding into it. They are lit like the beach: sun through the heightfield and
rock shadows, `sunShadowVisibility(p, n)` for plants, GI or sky ambient, water above them; thin
leaves are two-sided with a little translucency. The terrain gets the contact shadow and occlusion
of the larger pieces (`litterContact`) and, beyond the reach of the meshes, patches of leaf colour
(`litterPatches`).

### Dug from under

When the ground is dug away from under a stiff piece (chip, twig, husk, branch, coconut) within
10 m of the camera, `litter_cull` reports it: at one of seven points under it (middle, ends, half
way, sides) the drawn surface lies more than 3.5 cm below the plane it rests on, where the main
sand grid is more than 2 cm below the undisturbed beach (a dug hole, not a natural hollow). Up to
8 pieces a frame go into `LitterDraw.fallenPieces`, read back with the pick answer. The CPU
(`GroundCover::drop_undermined`) inserts each key into the taken table once and puts a light body
where the piece lay, exactly like a picked piece but left free: it falls, tips or rolls into the
hole. Leaves (too light to matter) stay on the plane; leaflets and fronds drape.

### Picking up

E with the reticle on a piece (and no rock nearer) inserts its key into the taken table and puts a
light body into the rock solver where the piece lay (`Engine::put_light`, its shape and mass from
`litter_shapes.rs`, material `LITTER_WOOD` or `LITTER_NUT`, at least 30 g), then hands it to the rock
grip (`script_take`): carried and thrown like a stone, and it floats (its density is far below that
of water). At most `max_bodies` bodies live at a time; beyond that the one that rested longest is
frozen where it lies and drawn as a loose piece (256 loose pieces at most, the oldest go first). A
branch joins the branches near the player instead.

### Branches

Sticks and branches lying near the player are bodies like the movable rocks
(`branch_field.rs`). `litter_wake.comp` reports every branch of the scatter within 25 m of the eye
that is not taken yet, with the pose `litter_cull` draws it at, up to 24 a frame; the CPU takes the
nearest first (160 branch bodies at most), inserts its key into the taken table and lays a body there
asleep: a compound of capsules along its wood (`physics::capsule_shape`), whose closed mesh of prisms
of the same cross-section serves the sand contact, the water forces and the inertia, with the mass
of its dry wood (0.3-1.8 kg), in the light group: the player's capsule kicks it aside, rocks strike it,
branches collide with each other, with palm trunks and with rocks. Asleep it costs nothing but a
probe now and then; it wakes when something touches it, when the sand under it is dug away or washed
off (a body laid down asleep counts every point that rested on the sand, `check_sleeper`), or when
the water pulls harder than the sand holds; it then falls, rolls, floats and drifts like any body,
and the hands take, carry and throw it (rock grab, or E on a branch the GPU has not reported yet).
Beyond 32 m a branch at rest leaves the solver: one that never moved (3 cm, 2.5 degrees) goes back to
the scatter (`TakenItems::remove`, backward shift deletion keeps the probe sequences), one that moved
stays where it lies, drawn as a loose piece, and gets its body back when the player comes within
25 m again.

## Budget

RTX 5050 Laptop, 1080p, High (12 m): wash 0.02 ms; cull about 11k cells and some 2-4k instances
0.05-0.1 ms; wake (1.2k cells of the large grid) about 0.01 ms; pick and settle negligible; litter
draws 0.1-0.2 ms (100-150k vertices under the grove); terrain contact and patches 0.05-0.1 ms on
grove pixels only (early out on bare map); soil in the sand step a few percent of the sand evolve.
About 0.3-0.4 ms in all; Low and Medium shorten the draw distance and thin the litter.

Bodies (CPU, estimate): 50-150 branches within 25 m under a dense grove, asleep almost all the time
(Rapier keeps them in sleeping islands; the engine skips them and gives them an eighth of the probe
attention); a branch that is kicked or undermined costs what a small rock costs while it moves. Up
to 96 moving pieces of plants after digging out a few shrubs, each a hull of at most 40 vertices;
they come to rest within a few seconds. `branch_field` and `litter_bodies` (CPU scopes under
`ground_cover`) stay well below 0.1 ms; the bodies' own cost shows under `physics`.

Forest floor scans (estimate, not measured): on grove pixels 3 fetches (colour, normal, surface) per
layer, mostly one litter and one soil layer, about 20% more in the seams of the detiling, plus 4-9
height fetches of the parallax within 7 m; nothing on bare sand beyond three map lookups, nothing
past 75 m. BC compression keeps the cache footprint at 3 bytes per texel. Expected 0.2-0.35 ms at
1080p with the grove filling half of the screen; parallax off (Low) saves about a third.

## Known gaps

- The litter does not cast sun shadows on itself or on other litter; the terrain only gets the
  approximate contact shadow of the larger pieces. Once the flora port fills `sunShadowVisibility`,
  litter receives the shadow of the palms (litter.frag already multiplies it in).
- Washed litter does not travel: the wash map removes it where the swash runs and a global afloat
  count feeds the wrack line. Pieces that were picked up float as real bodies.
- Frozen loose pieces (beyond `max_bodies`, and pieces of plants beyond 96) cannot be picked up again.
- Litter bodies, branches included, do not print into the sand (the sand body maps follow rocks
  only), and do not block the water (only rocks are in the solid map).
- Twigs, fronds and coconuts stay part of the scatter until they are picked up or undermined: only
  branches become bodies near the player. A branch over a rock or a palm trunk is laid down where
  the scatter drew it and is pushed out when it wakes.
- `GroundParams.dynamicItems` draws the 768 loose pieces nearest to the eye; farther ones wait.
- Very light pieces (a single leaflet) get a minimum body mass of 30 g.
- A piece is reported as undermined only when the hole reaches one of its seven sample points;
  pieces farther than 10 m from the camera wait until the camera comes near. Pieces that fell into
  a hole count against `max_bodies` like picked ones (the oldest resting body is frozen).
- The scans are broadleaf forest floors graded to the island; none shows dry palm leaflets, which
  come only from the litter meshes. The repeat of Ground023 is not published (2 m assumed).
- The parallax shifts the fetch, not the depth: leaves do not occlude meshes or cast shadows into the
  scan, and the sand detail (footprints, grains) is not displaced with it.
- The side projections are blended linearly, not by height; on a 45 degree wall both are visible at
  half strength. The sand material itself (grains, speckles) is still projected from above only.
- Litter of the ground map that the swash moved a few cm up or down (with the sand) fades as if dug or
  buried; in the grove the sand only moves where the player works it.
- The cost above is an estimate; it has not been profiled on the RTX 5050 Laptop.
