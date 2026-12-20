// Tiles of the main sand grid (binding 159): which are awake, and what the tools meet. Shared by the
// grid passes and by everything that edits the grid from outside (the detail window, particles),
// which must wake the tiles it changes so that both halves of the height pair agree again.
#ifndef SAND_TILES_GLSL
#define SAND_TILES_GLSL

// Cells per side of a tile, and the most tiles (a 2048 grid).
#define SAND_TILE 16
#define SAND_MAX_TILES 16384
#define SAND_TILE_OPS 16

// Reasons for a tile to be awake.
const uint SAND_CHANGED = 1u; // something changed here in the last step
const uint SAND_TOUCHED = 2u; // a tool is at work
const uint SAND_WATER = 4u;
const uint SAND_SOLID = 8u;
const uint SAND_BODY = 16u;   // the sand settles around a body

layout(std430, set=0, binding=159) buffer SandTiles {
	uint args[4];                 // indirect dispatch of sand_evolve: x, y, z, unused
	vec4 feel[SAND_TILE_OPS];     // what each tool meets, see sand_touch.comp
	uint flags[SAND_MAX_TILES];   // persistent: changed in the last step
	uint needs[SAND_MAX_TILES];   // reasons of this step, see sand_scan.comp
	uint list[SAND_MAX_TILES];    // awake tiles: x | y << 10 | reasons << 20
} uSandTiles;

// Wakes the tile of sand cell `cell` of a grid with `cells` cells per side.
void sandWakeTile(ivec2 cell, int cells) {
	int count = cells / SAND_TILE;
	ivec2 tile = clamp(cell / SAND_TILE, ivec2(0), ivec2(count - 1));
	atomicOr(uSandTiles.flags[tile.y * count + tile.x], SAND_CHANGED);
}

#endif
