"""Repacks the forest floor scans (assets/ground/LICENSES.md) into the three maps the game embeds.

Usage: python -I tools/ground_textures.py <download directory> <assets/ground>

The download directory holds the 2K JPG maps as published (names in SETS below). Every set becomes
	albedo.jpg   sRGB colour
	normal.jpg   OpenGL tangent normal (red +X, green +Y up the image), 4:4:4
	surface.jpg  red height (displacement), green roughness, blue ambient occlusion, 4:4:4
at 2048 x 2048. Requires Pillow.
"""

import os
import sys

from PIL import Image

SIDE = 2048

SETS = {
	"humus_leaves": {
		"albedo": "Ground023_2K-JPG_Color.jpg",
		"normal": "Ground023_2K-JPG_NormalGL.jpg",
		"height": "Ground023_2K-JPG_Displacement.jpg",
		"roughness": "Ground023_2K-JPG_Roughness.jpg",
		"occlusion": "Ground023_2K-JPG_AmbientOcclusion.jpg",
	},
	"leaf_litter": {
		"albedo": "forest_leaves_04_diff.jpg",
		"normal": "forest_leaves_04_nor_gl.jpg",
		"height": "forest_leaves_04_disp.jpg",
		"roughness": "forest_leaves_04_rough.jpg",
		"occlusion": "forest_leaves_04_ao.jpg",
	},
	"sandy_soil": {
		"albedo": "park_dirt_diff.jpg",
		"normal": "park_dirt_nor_gl.jpg",
		"height": "park_dirt_disp.jpg",
		"roughness": "park_dirt_rough.jpg",
		"occlusion": "park_dirt_ao.jpg",
	},
}


def load(directory, name, mode):
	image = Image.open(os.path.join(directory, name))
	if mode == "L" and image.mode != "L":
		image = image.getchannel(0)
	image = image.convert(mode)
	if image.size != (SIDE, SIDE):
		image = image.resize((SIDE, SIDE), Image.LANCZOS)
	return image


def repack(directory, target, name, maps):
	folder = os.path.join(target, name)
	os.makedirs(folder, exist_ok=True)
	albedo = load(directory, maps["albedo"], "RGB")
	albedo.save(os.path.join(folder, "albedo.jpg"), quality=88, subsampling=2, optimize=True)

	normal = load(directory, maps["normal"], "RGB")
	normal.save(os.path.join(folder, "normal.jpg"), quality=90, subsampling=0, optimize=True)

	channels = [load(directory, maps[key], "L") for key in ("height", "roughness", "occlusion")]
	surface = Image.merge("RGB", channels)
	surface.save(os.path.join(folder, "surface.jpg"), quality=90, subsampling=0, optimize=True)


def main():
	directory, target = sys.argv[1], sys.argv[2]
	for name, maps in SETS.items():
		repack(directory, target, name, maps)
		print(name, "done")


if __name__ == "__main__":
	main()
