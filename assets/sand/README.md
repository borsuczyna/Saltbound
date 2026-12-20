# Beach material

The source is [Sand 03](https://polyhaven.com/a/sand_03) by Charlotte Baglioni,
published by Poly Haven under [CC0](https://polyhaven.com/license).
The game embeds the two derivatives below. No download is needed at runtime.

- `minerals.jpg` stores the 4096² monochrome diffuse pattern. The shader uses
  deviations from its mean as contrast on top of the island's sediment colours.
- `relief.jpg` packs tangent X and Y from the OpenGL normal in red and green,
  and remaps the 76–90% roughness interval into blue at 2048². The loader
  expands it to RGBA8. Both textures are sampled as UNORM data with linear
  mip chains. The primary tile spans two metres.

To rebuild from [the original downloads](https://api.polyhaven.com/files/sand_03)
using ImageMagick, run these commands from this directory. Keep only the two
derived maps in the repository.

```sh
base=https://dl.polyhaven.org/file/ph-assets/Textures/jpg/4k/sand_03
for map in diff nor_gl rough; do
    curl -fL "$base/sand_03_${map}_4k.jpg" -o "/tmp/sand_03_${map}.jpg"
done
convert /tmp/sand_03_diff.jpg -colorspace Gray -strip -quality 91 minerals.jpg
convert /tmp/sand_03_nor_gl.jpg -resize 2048x2048! -channel RG -separate +channel \
    \( /tmp/sand_03_rough.jpg -resize 2048x2048! -level 76%,90% \) \
    -channel RGB -combine +channel -type TrueColor -sampling-factor 4:4:4 -strip -quality 91 relief.jpg
```
