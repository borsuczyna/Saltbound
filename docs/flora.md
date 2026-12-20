# Vegetation: palms, shrubs, grass and the sun shadow map

Everything is procedural and deterministic per island seed: the meshes are generated at startup
(no assets), the planting follows the island's shared grove density and shore distance, and the
GPU culls, animates and draws the plants. Parts ported from swash (MIT, Copyright (c) 2026 Zicore)
carry the port header; see "Flora port" in `docs/swash_port.md`.

## Generation (`src/world/flora`)

| File | What |
|---|---|
| `random.rs` | PCG32 `FloraRng` (forkable streams) and hashes |
| `mesh.rs` | `FloraVertex` (8 words: position, snorm normal + material, param, across + baked occlusion, wind weights, tint + extra) and `MeshBuilder` (ribbons, tubes, seamed tubes) |
| `trunk.rs` | Coconut trunk: leaning axis that recovers towards the vertical (C) with an optional S bend and a two-frequency meander; taper, mid swelling, crown shaft swollen by the leaf bases; a lobed bole that goes on 0.4 m into the sand; leaf-scar rings as a ring coordinate (integrated along the axis, closer near the crown) offset round the trunk (tilt that turns along it, waviness), each ring its own depth; near the foot the lip over every scar is modelled (8 vertex rings per scar up to 3.5 m, fading to 2 by 6 m), normals from the surface's derivatives; the seam is duplicated so the bark coordinate round the trunk runs 0..1 |
| `roots.rs` | Root plate: 10 stouter and 34 thin roots leaving the bole just above the sand and diving into it (nearest level, mature palms) |
| `crown_base.rs` | Under the crown: a fibrous leaf sheath clasping the crown shaft below every frond (narrowing into the petiole, older ones outside, ragged lower edge) and 5 broken old frond stubs (boots) on mature palms |
| `frond.rs` | Pinnate frond: curved rachis (elevation, droop, curl) on a stout petiole; leaflets per side scaled by the frond length, raised in a V on young fronds and let down in an inverted V on old ones, gravity hang, each folded along its midrib (two strips, own normals) at the nearest level and flat with bent normals beyond; ragged gaps, dry hanging variant |
| `palm.rs` | Crown by golden-angle phyllotaxis (spear leaf, age-based droop and inner shade), dry fronds hanging under the crown (spread over the sand on young palms), coconut bunches, sheaths, boots and roots |
| `shrub.rs` | Naupaka (rosettes of spoon leaves at stem tips) and sea hibiscus (side branches, heart-shaped leaves); cupped three-row leaf blades |
| `species.rs` | The catalogue: 4 mature palms built with different leans (0.06, 0.24, 0.42, 0.62 rad) and S bends, 2 small young palms (stem all leaf bases), 3 naupaka, 2 hibiscus, grass; detail of the 3 mesh levels |
| `library.rs` | All models x 3 levels in one vertex and one index list (indices local to the model), plus the index pattern of the procedural tussocks |
| `placement.rs` | Port of swash `lagoonFlora.ts`: dart throwing kind by kind (palms, young palms, hibiscus, naupaka), each with a gap within its layer, a liking of the ground and a scale spread |
| `grass.rs` | Tussocks on a jittered grid where grass likes it: under the grove, on the dunes behind the beach, in clumps |
| `colliders.rs` | Trunk capsules (3 per mature palm along the curved axis) |

Mature palm LOD0 is about 58-63k triangles (25-27 green and 4-6 dry fronds of ~53 folded leaflets a
side, 1.05 m long and 5.8 cm wide at the longest; trunk, roots and sheaths ~6k), LOD1 ~7.5k (26
flat leaflets a side, widened 1.75x), LOD2 ~1.7k: 13-15 m high with crowns of about 4.5 m radius
(swash TreeGen proportions). The vertex `extra` byte is the trunk's height share or the share along
a leaflet or leaf; `param` is the ring coordinate on a trunk. Unit tests (`src/world/flora/tests.rs`) check that
generation and planting are deterministic, that levels shrink, and that palms keep off the beach
and gather in the grove.

### Where things grow

Inputs: `Island::grove_density` (0 open beach .. 1 closed canopy, shared with the ground port),
`Island::shore_distance`, the island height and slope, and the rock field. With `wood` = shore
distance - 12 m (the half-dense edge of the grove):

- **palms** like the grove (`0.9 * grove`) and a band along its edge (`wood` -6..5 m), patchy along
  the shore; never within 6.5 m of the water. Edge palms lean out towards the sea: direction =
  down the shore-distance gradient +- 0.45 rad, amount from 0.55 rad at the edge to 0.08 inside
  (swash), realised by the model built with the nearest lean plus a small tilt of the foot;
- a few small **young palms** at the edge and under the grove, many **sea hibiscus** where the
  wood opens up, **naupaka** as a dense patchy hedge in front of the wood, clumps inside it and a
  few bushes on the sand (seed 7: 53 palms, 14 young palms, 266 shrubs);
- **grass** on the dunes behind the beach (from ~5.5 m from the water) and under the grove, in
  sparse clumps (0.95 m grid); never on steep sand, near trunks or in rocks.

The density setting scales the number of tries (palms by its square root).

## Rendering (`src/renderer/flora`, `shaders/flora`)

Bindings (see `shaders/common/bindings.glsl`):

| Binding | Content |
|---|---|
| 180 | plant vertices (pulled by `gl_VertexIndex`) |
| 181 | instances: foot + scale, rotation, model, seed (sorted by model) |
| 182 | models: bounds, crown, height, swing, stiffness, first draw slots, level height |
| 183 | visible list: (instance, dither band + level + heightfield sun visibility) |
| 184 | frame state (`flora_frame.glsl`: shadow projection, frustum, levels, wind, bend window, player) followed by the indexed indirect draws |
| 185 | bend field, 128 x 128 cells of 25 cm around the camera, toroidal |
| 186 | `uSunShadow`, the sun shadow map (D16, layer 0 plants, layer 1 rocks) |
| 187 | `uFloraCanopy`, canopy cover and heights over the domain (RGBA8 256^2) |
| 188-189 | free (impostors) |

Per frame, before the simulation (`FloraRenderer::record_prepare`):

1. the frame state and the draw template (zero instance counts) go into binding 184;
2. `flora_bend.comp`: one damped spring per bend cell (0.8 Hz, damping 0.45, swash `field.wgsl`),
   driven by the wind with gust patches running downwind, pushed aside by the player's feet and by
   rocks lying in or rolling through the grass;
3. `flora_cull.comp`, one thread per instance: frustum, draw distance with a dithered fade,
   level by distance / level height (switches at 2.4 and 6.5, swash `Flora.ts`, scaled by the detail
   setting; palms count half their height, so their folded leaflets end at ~20 m on Ultra and the
   middle level at ~53 m) with an 18 % dithered crossfade; grass near (28 blades) / far (10 wider blades) at
   12 m; for the sun every instance touching the shadow map at level 0/1 near (quality; palms at
   least 1) and 2 beyond 30 m. Entries are appended with atomics into the range of their draw. The heightfield's
   sun visibility at foot and top is stored in the entry, so dunes shade plants for free;
4. the plants are drawn into the plant layer of the shadow map (depth only, slope-scaled bias),
   and the rock proxies into the rock layer (`sun_shadow_rocks.vert/frag` march the distance
   field along the sunlight) whenever the rocks or the projection changed.

After the opaque pass, `record_draw` draws all meshes with one `vkCmdDrawIndexedIndirect` (every
model and level) and the grass with another, into the HDR and ambient targets with the opaque
depth (TAA and screen AO treat plants like any opaque surface).

Vertex shaders: `flora_vertex.glsl` (wind from swash `plant.wgsl`: whole-plant sway with the square
of the height share, gusts, frond swing and bob growing with the share along the rachis, leaflet
flutter about the midrib; the model's stiffness divides sway and swing (palm 1, young palm 3.5,
shrub 3) and the flutter by its square root, so small plants barely sway while their leaves still
flutter; low plants add the bend field, divided by the stiffness for woody ones) and `flora_grass_blade.glsl` (swash
marram: blades spread by a low-discrepancy sequence, arching out, dead ones flopping, quiver; the
foot follows the live sand, buried tussocks sink and dug-out ones vanish).

`flora.frag` (`flora_material.glsl`, `flora_bark.glsl`, `flora_leaf.glsl`, `flora_lighting.glsl`;
all procedural, no texture files):

- **bark**: pale grey-beige weathered wood, long darker streaks, vertical fissures (ridged noise
  that wraps round the trunk), fine fibres, the scar crease with its lip, unevenly deep and broken
  in places; pale and dark lichen (more on the shaded underside), bleached where the trunk faces
  up, damp and sand-stained at the foot, browner under the crown. The relief bends the normal by
  bump mapping without tangents (`flora_bump.glsl`, Mikkelsen 2010) and darkens its hollows
  (cavity); fissures and fibres fade with the pixel footprint, the crease with the ring footprint;
- **fibre** of the sheaths (woven, hairy), **roots**, the golden **petiole** turning green along the
  **rachis**;
- **leaflets**: deep saturated green and glossy above (roughness 0.3), paler and matte below, pale
  midrib, fine parallel veins, some tips dried brown; transmission yellow-green, strongest at the
  thin edges, darker at the midrib and veins; **shrub leaves** waxy with pinnate veins; dead fronds
  straw to grey-brown;
- roughness of leaves rises with the pixel footprint (specular anti-aliasing); the level of
  detail dither is applied after shading, so the screen derivatives stay defined.

Light: sun through the shadow map (plants and rocks), the heightfield shadow, the crown's own shade
beyond the map (swash `flora_crown`); leaves are two-sided and translucent: diffuse light through
the blade on faces turned from the sun, plus a forward-scattered lobe (wide and a bright core)
when looking towards the sun through them, so a folded leaflet shows one lit and one glowing half;
diffuse sky and ground from the GI clipmap (`giObjectIrradiance`, fading to the sky harmonics high
in the crown) or the sky harmonics, dimmed by the baked occlusion (older, lower fronds darker
inside the crown) and the cavity; GGX sheen and sky reflection; aerial perspective or underwater
fog.

### Sun shadow map (`shadow_fit.rs`, `shaders/common/sun_shadow.glsl`)

One orthographic map along the sun, 64 m across on Ultra (56 / 48 / 40 m on High / Medium / Low;
2048^2, 2048^2, 1536^2, 1024^2 texels: 3.1 cm per texel on Ultra), centred a third of its size
ahead of the camera. The centre snaps to 64-texel steps in the light's plane and 8 m along the
sun, the sun direction is quantised: no shimmering, and the rock layer is redrawn only when the
projection steps or rocks move. The depth range grows as the sun sinks so that a 16 m palm still
casts onto the edge of the map. Lookups: normal offset (more at grazing light), five bilinear
comparisons (about 3 texels of penumbra); beyond the map the canopy map stands in for the plants.

- `sunShadowVisibility(p, n)`: plants and rocks. Used by the plants themselves; the ground port's
  litter should use it too.
- `sunShadowPlants(p, n)`: plants only, for shaders that trace the rocks already: terrain, rocks,
  water glitter, held clumps, sand particles (`sand_particle_light.comp`), GI radiance and path
  tracing (scatter).
- `sunShadowMapCoverage(p)`: 1 inside the map.

### Global illumination

- `gi_radiance.comp` multiplies the sun on every clipmap texel by `sunShadowPlants`: the grove
  floor is in shade, so its bounce light is darker too;
- `gi_gather.comp` multiplies the sky visibility by `floraSkyOpenness` (canopy map): less sky
  under the crowns; the non-GI terrain path does the same with its horizon occlusion;
- plants receive the GI through `giObjectIrradiance`.

## Interaction

- Grass and shrubs lean away from the player's feet and from rocks (bend field), and spring back.
- Roots hold the sand: no tool digs under a palm, a young palm or a shrub, and the sand there does
  not slide or wash away (root plates, see "Tools, prints and wash" in `docs/sand_architecture.md`).
- Palm trunks are fixed capsules in the physics world (`src/physics/obstacles.rs`,
  `RockBodies::set_obstacles`, group `FIXED_BODY`): the player walks round them, thrown rocks
  bounce off.

## Settings

`FloraSettings` (`src/config.rs`, `Quality::flora()`), panel tab "Flora": vegetation on/off,
quality presets, density (replants), draw distance (160 / 120 / 90 / 70 m), grass distance,
detail (level switch scale), sun shadows, grass shadows, shadow area, wind.

## Cost (estimate, RTX 5050 Laptop, 1080p, Ultra, inside the grove)

| Pass | Estimate |
|---|---|
| bend + cull (compute, ~1.5k instances) | < 0.05 ms |
| shadow map, plant layer (2048^2, ~40 palms at LOD1 (~7.5k triangles) + shrubs + near grass) | 0.3-0.5 ms |
| rock layer (only when the projection steps or rocks move) | ~0.1 ms when redrawn |
| view: meshes (~0.8-1.2 M triangles: ~10-15 palms at LOD0 within 20 m) + grass (~0.15 M) with two-sided leaf shading, procedural bark | 1.0-1.7 ms |
| shadow lookups added to terrain, water, rocks, GI | ~0.1-0.2 ms |

Total about 1.6-2.5 ms on Ultra; Medium/Low halve it through density, distances and map size. The
detail setting (or `level_height` in `gpu_layout.rs`) is the lever if the grove is too heavy.

## Known gaps

- No textures: bark and leaves are procedural. A scanned palm bark or leaflet atlas (CC0) would add
  photographic detail; bindings 188-189 are free for it.
- Leaflets are geometry, not alpha cards: at the middle level they are widened to keep the cover,
  so the crown thins slightly at the 20 m switch.

- No impostors yet: beyond LOD2 plants fade out at the draw distance (bindings 188-189 kept free).
- No motion vectors: TAA reprojects plants by depth like everything else, so fast fronds may
  ghost slightly.
- The bend field only covers 32 m around the camera; palms themselves do not bend away from
  rocks, and rocks do not uproot plants.
