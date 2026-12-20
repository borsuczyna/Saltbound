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
| T / Y | sun higher / lower (time of day) |
| F2 | cycle debug view (moisture, water depth, disturbance, normals) |
| F3 | toggle statistics in the window title |
| F5 | regenerate island |
| F6 | toggle hybrid path tracing (also `--path-trace`) |
| F7 | toggle the optional shoreline lighting reference rock (also `--rock`) |
| Esc | release mouse, press again to exit |

## Shore lighting preview

```sh
cargo run --release -- --path-trace --rock --sun 5
```

Look towards the shoreline at spawn. Toggle F6 without moving to compare lighting.
Leave TAA enabled for temporal filtering. Both new options default to off.

Primary visibility uses rasterization. The optional fragment shaders trace local
secondary rays in world space against the live heightfields, the reference rock
and approximate airborne sand bounds. Paths sample diffuse light and glossy rock
reflections, with explicit sun lighting and up to two secondary hits. Ray range
is 32 m. Distant lighting and transmission use approximations. This software
implementation needs no Vulkan RT extensions. It can cost substantial GPU time
and show noise in motion. The F7 rock is a lighting test object with no collision
or flow displacement.

Documentation of the architecture: `docs/ARCHITECTURE.md`.
