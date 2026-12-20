//! Developer test: dumps the generated height grid to `target/height_<seed>.f32`
//! (raw little-endian f32, 1024x1024 over the 160 m domain) for `tools/height_view.py`.

#[cfg(test)]
mod tests {
	use crate::world::island::{Island, IslandParams};

	#[test]
	fn dump_height_grid() {
		let seed: u32 = std::env::var("DUMP_SEED").ok().and_then(|text| text.parse().ok()).unwrap_or(7);
		let island = Island::new(IslandParams { seed, domain_size: 160.0, ..Default::default() });
		let resolution = 1024;
		let texels = island.generate(resolution);
		let bytes: Vec<u8> = texels.iter().flat_map(|texel| texel[0].to_le_bytes()).collect();
		std::fs::write(format!("target/height_{seed}.f32"), bytes).unwrap();
		let (spawn, direction) = island.find_spawn();
		println!("spawn {spawn:?} seaward {direction:?}");
	}
}
