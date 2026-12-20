//! Litter taken from the ground. An item of the scatter is a pure function of its cell
//! (`shaders/litter/litter_common.glsl`), so the ground remembers only the keys of the items that
//! left it: an open addressing table uploaded with every frame (`GroundParams.taken`), which the
//! cull, the pick and the contact shading look up with the same hash and probing.

/// Slots of the table; mirrors GROUND_TAKEN_SLOTS.
pub const TAKEN_SLOTS: usize = 4096;
/// Longest probe sequence the shaders follow; mirrors the loop in litterTaken.
const LONGEST_PROBE: usize = 16;
/// Items remembered at most: half the table keeps the probe sequences short.
const MOST_TAKEN: usize = TAKEN_SLOTS / 2;

/// First slot of a key, as `litterSlot` computes it.
fn slot_of(key: u32) -> usize {
	(key.wrapping_mul(2654435761) >> 20) as usize
}

pub struct TakenItems {
	table: Vec<u32>,
	count: usize,
}

impl Default for TakenItems {
	fn default() -> Self {
		Self { table: vec![0; TAKEN_SLOTS], count: 0 }
	}
}

impl TakenItems {
	/// Remembers that the item of `key` left the ground. False when the table is full or the probe
	/// sequence too long: the item then stays drawn where it lay as well.
	pub fn insert(&mut self, key: u32) -> bool {
		if key == 0 || self.count >= MOST_TAKEN {
			return false;
		}
		let mut slot = slot_of(key);
		for _ in 0..LONGEST_PROBE {
			match self.table[slot] {
				0 => {
					self.table[slot] = key;
					self.count += 1;
					return true;
				}
				stored if stored == key => return true,
				_ => slot = (slot + 1) % TAKEN_SLOTS,
			}
		}
		false
	}

	pub fn contains(&self, key: u32) -> bool {
		let mut slot = slot_of(key);
		for _ in 0..LONGEST_PROBE {
			match self.table[slot] {
				0 => return false,
				stored if stored == key => return true,
				_ => slot = (slot + 1) % TAKEN_SLOTS,
			}
		}
		false
	}

	pub fn clear(&mut self) {
		self.table.fill(0);
		self.count = 0;
	}

	/// The table as the shaders read it.
	pub fn table(&self) -> &[u32] {
		&self.table
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn key(layer: u32, x: i32, z: i32) -> u32 {
		0x8000_0000 | (layer << 28) | (((z + 8192) as u32) << 14) | (x + 8192) as u32
	}

	#[test]
	fn remembers_what_was_taken() {
		let mut taken = TakenItems::default();
		for x in -20..20 {
			for z in -20..20 {
				assert!(taken.insert(key((x & 1) as u32, x, z)));
			}
		}
		for x in -20..20 {
			for z in -20..20 {
				assert!(taken.contains(key((x & 1) as u32, x, z)));
				assert!(!taken.contains(key(2, x, z)));
			}
		}
		assert!(taken.insert(key(0, 0, 0)));
		taken.clear();
		assert!(!taken.contains(key(0, 0, 0)));
	}

	#[test]
	fn stops_before_the_table_fills() {
		let mut taken = TakenItems::default();
		let stored = (0..TAKEN_SLOTS as i32).filter(|&i| taken.insert(key(0, i % 64, i / 64))).count();
		assert!(stored <= MOST_TAKEN);
		assert!(stored >= MOST_TAKEN * 9 / 10);
	}
}
