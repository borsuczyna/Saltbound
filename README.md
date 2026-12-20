# Saltbound

Interactive physical tropical island on native Vulkan 1.3 (Rust, `ash`). GPU-resident
sand + shallow-water simulation, spectral FFT ocean, Hillaire atmosphere, first-person play.

## Build and run (Windows x64)

Requirements: stable Rust, Vulkan SDK (provides `glslc`; `VULKAN_SDK` is detected, or `glslc` on PATH),
a Vulkan 1.3 GPU (NVIDIA preferred automatically).

```
cargo run --release
```
or `run.bat`. Shaders in `shaders/**` are compiled to SPIR-V by `build.rs` on every build.

Options: `--quality low|medium|high|ultra`, `--seed N`, `--validation`, `--no-validation`,
`--screenshot out.png --frames 240 --pos x,y,z --look yawDeg,pitchDeg --sun elevationDeg --exposure e --tool dig|deposit|push|grab --fly --debug 0..4`.

## Controls

| Input | Action |
|---|---|
| WASD / mouse | move / look |
| Shift, Space, Ctrl | sprint, jump / swim up, crouch / swim down |
| Hold left mouse | lift one scoop within 5 m, move it with the camera, release to drop or flick to throw |
| Shift + left mouse | dig into inventory (bottom bar) |
| Right mouse | deposit carried sand |
| Middle mouse | push / bulldoze sand |
| Mouse wheel | brush radius |
| F | fly mode |
| Tab | open or close the environment panel and release or restore the cursor |
| F3 | show or hide the profiler window (see `docs/profiler.md`) |
| T / Y | scrub time forward / backward and pause playback |
| Esc | close the panel, otherwise release mouse or exit |

## Environment panel

Press **Tab** to edit the running simulation with the mouse. The pages (Sky,
Waves, Light, Sand, Rocks, Ground, Flora, Audio, View, Profiler) are listed in
a sidebar on the left. The panel uses Dear ImGui after tone mapping and starts closed. Building imgui-sys requires
a C++ compiler, such as Visual Studio Build Tools with the C++ workload.

- **Sky** sets the hour, day length in real minutes, sunrise bearing, solar power,
  sky intensity and moonlight. Enable Run 24h cycle to animate the sky.
  The simplified island orbit has sunrise at 06:00 and sunset at 18:00.
- **Waves** controls incoming swell amplitude, period, rotation, cross sea, drag,
  bed friction, boundary drive and foam production and decay. The boundary
  wave takes time to reach shore. These settings affect the local solver.
- **Light** controls diffuse RTGI, optional glossy rays, the shoreline rock,
  automatic or manual exposure, bloom and vignette.
- **Sand** controls the brush, erosion, deposition, moisture and avalanches.
  Regenerating the island discards terrain edits after confirmation.
- **View** controls flight, HUD, title statistics, field of view and debug modes.

## Beach material

In **Tab → Sand**, each appearance slider defaults to 1. Set a slider to 0
to isolate its contribution.

| Control | Effect |
|---|---|
| Mineral detail | Contrast, small cavities, normal variation and roughness from the [sand scan](assets/sand/README.md) |
| Ripple height | Displaced wind ripples, surface normals and local shadows. Digging, trampling and water suppress the ridges. |
| Beach scatter | Density of pebbles, shell chips, twigs and clods within 7 m. New deposits bury them. They are visual details with no collision. |
| Wet sheen | Residual reflection as the water recedes. The free water surface has its own reflection. |

[Compare the original and updated sand](docs/sand-comparison.jpg) at fixed
exposure and an 11° sun. Left is the original. From top to bottom the views
show dry sand, an excavation and the waterline. To reproduce the camera setups
at the same simulation steps, run the following at 1280×720.

```sh
cargo run --release -- --preset tools_close --quality medium --sun 11 --exposure 2.6 --frames 2 --screenshot dry.png
cargo run --release -- --preset excavated --quality low --sun 11 --exposure 2.6 --frames 13 --screenshot pit.png
cargo run --release -- --preset swash_top --rock --quality medium --sun 11 --exposure 2.6 --frames 2 --screenshot wet.png
```

## Shore lighting preview

```sh
cargo run --release -- --rtgi --rock --sun 5
```

Look toward the shoreline at spawn. The RTGI checkbox compares the original lighting with a
world-space, one-bounce diffuse cache. The rock checkbox toggles a visual-only rock without
collision or water displacement. Both options default to off. The legacy
`--path-trace` switch additionally enables per-pixel glossy paths when RTGI is on.

The compute shader samples terrain height and wetness every frame. Each 8×8 tile
compares its quantized inputs (1/128 m height and 16 wetness intervals) with the
previous snapshot. Changed tiles and their neighbours update outgoing light.
A second ring gathers 32 cosine-weighted rays per cell over seven cells of range.
Unchanged tiles skip the ray loops. Changing sun direction, rock or lighting
mode invalidates the cache. During clock playback the cache follows the sun
in quarter-degree increments. Camera motion and exposure alone do not.
The 256×256 surface field covers the simulation domain. Raised objects use an
approximation from the ground below. Waves and airborne grains receive cached
light but do not invalidate it. Direct shading and view-dependent reflections
still run each frame. No hardware RT extensions are required.

To inspect updates, start with `--rtgi --debug 9` and dig on dry ground.
Red marks changed tiles, green the source-light ring, blue the remaining gather
ring. Black means no GI work for that tile. Shoreline wetness may keep changing
with the simulation. Compare the GPU profiler's `light_cache` timings while
stationary, digging and moving the sun.

Documentation of the architecture: `docs/ARCHITECTURE.md`.
