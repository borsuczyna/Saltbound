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
| Esc | release mouse, press again to exit |

Documentation of the architecture: `docs/ARCHITECTURE.md`.
