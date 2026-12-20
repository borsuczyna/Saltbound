# Palm bark scan

The trunks of the coconut palms use one photogrammetry scan released under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) (public domain, no attribution
required; credited here anyway). The game embeds the derivatives in this folder; no download is
needed at runtime (`src/renderer/flora/bark_textures.rs`).

| Folder | Source | Authors | Licence | Published size | Use |
|---|---|---|---|---|---|
| `palm_bark/` | [Palm Tree Bark](https://polyhaven.com/a/palm_tree_bark), Poly Haven, 2K JPG (2048 x 4096) | Dimitrios Savva (photography), Rico Cilliers (processing) | [CC0](https://polyhaven.com/license) | 1.3 m wide | sun-bleached grey-brown coconut trunk: fibrous surface, horizontal leaf-scar rings, scratches and small holes |

The folder holds three 2048 x 2048 JPEGs, the scan squeezed to half its height (the shader stretches
it back by the rings):

- `albedo.jpg`: the colour map (sRGB), quality 88;
- `normal.jpg`: the OpenGL normal map (red +X, green +Y up the image), quality 90, 4:4:4;
- `surface.jpg`: red the displacement (height), green the roughness, blue the ambient occlusion,
  quality 90, 4:4:4.

About 4.4 MB in all. The game decodes them at startup with the forest floor loader
(`src/renderer/litter/floor`: mip chains in linear light, roughness widened by the spread of the
normals, BC3 sRGB colour + height, BC5 normal, BC5 roughness + occlusion).

The scan shows ten leaf-scar rings over its height. `tools/bark_textures.py` finds their rows from
the height map and writes them to `shaders/flora/flora_bark_rings.glsl`, so the bark shader can lay
every ring of the texture onto a ring of the modelled trunk (`src/world/flora/trunk.rs`).

## Rebuilding

Download the 2K JPG maps `diff`, `nor_gl`, `rough`, `ao` and `disp` of `palm_tree_bark` into an empty
folder (`https://dl.polyhaven.org/file/ph-assets/Textures/jpg/2k/palm_tree_bark/palm_tree_bark_<map>_2k.jpg`),
then run from the repository root:

```sh
python -I tools/bark_textures.py <download folder> assets/flora shaders/flora
```
