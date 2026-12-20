# Forest floor scans

The ground under the palm grove uses three photogrammetry scans, all released under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) (public domain, no attribution
required; credited here anyway). The game embeds the derivatives in this folder; no download is
needed at runtime (`src/renderer/litter/floor`).

| Folder | Source | Author | Licence | Published size | Use |
|---|---|---|---|---|---|
| `humus_leaves/` | [Ground 023](https://ambientcg.com/a/Ground023), ambientCG, 2K JPG | Lennart Demes (ambientCG) | [CC0](https://docs.ambientcg.com/license/) | 2 m (assumed, not published) | grey-brown humus with scattered dead leaves and twigs: the soil of the grove |
| `leaf_litter/` | [Forest Leaves 04](https://polyhaven.com/a/forest_leaves_04), Poly Haven, 2K JPG | Rob Tuytel | [CC0](https://polyhaven.com/license) | 1.5 m | dense dry leaves, twigs and dead grass: the litter layer |
| `sandy_soil/` | [Park Dirt](https://polyhaven.com/a/park_dirt), Poly Haven, 2K JPG | Christopher Melani | [CC0](https://polyhaven.com/license) | 3 m | sandy soil with small leaves: soil near the beach and between the humus patches |

Every folder holds three 2048 x 2048 JPEGs:

- `albedo.jpg`: the colour map (sRGB), quality 88;
- `normal.jpg`: the OpenGL normal map (red +X, green +Y up the image), quality 90, 4:4:4;
- `surface.jpg`: red the displacement (height), green the roughness, blue the ambient occlusion,
  quality 90, 4:4:4.

About 21.5 MB in all. The game decodes them at startup, builds the mip chains (colour in linear light,
roughness widened by the spread of the normals), block compresses them (BC3 sRGB colour + height,
BC5 normal, BC5 roughness + occlusion) and grades the colours to the island palette in the shader
(`shaders/common/floor_palette.glsl`).

## Rebuilding

Download the 2K JPG maps of the three assets into one folder (Poly Haven: `diff`, `nor_gl`, `rough`,
`ao`, `disp`; ambientCG: the `Ground023_2K-JPG.zip` maps `Color`, `NormalGL`, `Roughness`,
`AmbientOcclusion`, `Displacement`), then run from the repository root:

```sh
python -I tools/ground_textures.py <download folder> assets/ground
```

Poly Haven files: `https://dl.polyhaven.org/file/ph-assets/Textures/jpg/2k/<asset>/<asset>_<map>_2k.jpg`.
