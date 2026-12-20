//! Saltbound: interactive physical tropical island simulation on native Vulkan.

mod app;
mod audio;
mod excavation;
mod environment;
mod panel;
mod physics;
mod camera;
mod cli;
mod config;
mod game;
mod input;
mod ocean_spectrum;
mod player;
mod preset;
mod profiler;
mod renderer;
mod rock_script;
mod sand_script;
mod shaders;
mod sim;
mod vulkan;
mod world;

fn main() {
	let args = cli::Args::parse();
	app::App::new(args).run();
}
