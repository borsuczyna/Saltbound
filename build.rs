//! Compiles every GLSL shader under `shaders/` (recursively) to SPIR-V and generates a
//! lookup table `spv(name)` keyed by the shader file name, e.g. "terrain.frag".

use std::{env, fs, path::{Path, PathBuf}, process::Command};

fn find_glslc() -> String {
	if let Ok(sdk) = env::var("VULKAN_SDK") {
		let candidate = PathBuf::from(sdk).join("Bin").join("glslc.exe");
		if candidate.exists() {
			return candidate.to_string_lossy().into_owned();
		}
	}
	"glslc".to_string()
}

/// Collects all directories below `root` (including `root`) and all shader sources.
fn walk(root: &Path, directories: &mut Vec<PathBuf>, sources: &mut Vec<PathBuf>) {
	directories.push(root.to_path_buf());
	for entry in fs::read_dir(root).unwrap() {
		let path = entry.unwrap().path();
		if path.is_dir() {
			walk(&path, directories, sources);
		} else if matches!(
			path.extension().and_then(|extension| extension.to_str()),
			Some("comp" | "vert" | "frag")
		) {
			sources.push(path);
		}
	}
}

fn main() {
	let output_dir = PathBuf::from(env::var("OUT_DIR").unwrap()).join("shaders");
	fs::create_dir_all(&output_dir).unwrap();
	println!("cargo:rerun-if-changed=shaders");
	println!("cargo:rerun-if-changed=src");
	let stamp = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|duration| duration.as_secs())
		.unwrap_or(0);
	println!("cargo:rustc-env=BUILD_STAMP={stamp}");

	let mut directories = Vec::new();
	let mut sources = Vec::new();
	walk(Path::new("shaders"), &mut directories, &mut sources);

	let glslc = find_glslc();
	let mut failed = false;
	let mut table = String::from("pub fn spv(name: &str) -> &'static [u8] {\n\tmatch name {\n");
	for source in &sources {
		let name = source.file_name().unwrap().to_string_lossy().into_owned();
		let output = output_dir.join(format!("{name}.spv"));
		let mut command = Command::new(&glslc);
		command.args(["--target-env=vulkan1.3", "-O"]);
		for directory in &directories {
			command.arg("-I").arg(directory);
		}
		let result = command.arg(source).arg("-o").arg(&output).output().expect("failed to run glslc");
		if !result.status.success() {
			failed = true;
			eprintln!("shader {name} failed:\n{}", String::from_utf8_lossy(&result.stderr));
		}
		table += &format!(
			"\t\t{:?} => include_bytes!({:?}),\n",
			name,
			output.to_string_lossy().replace('\\', "/")
		);
	}
	table += "\t\t_ => panic!(\"missing shader {}\", name),\n\t}\n}\n";
	if failed {
		panic!("shader compilation failed");
	}
	fs::write(output_dir.join("table.rs"), table).unwrap();
}
