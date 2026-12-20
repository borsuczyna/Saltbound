//! Deterministic random numbers for the flora generators: a small PCG32 stream per plant part,
//! so the same seed always grows the same palm, whatever else is generated around it.

/// PCG32 (O'Neill 2014): 64-bit state, 32-bit output, one stream per odd increment.
#[derive(Clone)]
pub struct FloraRng {
	state: u64,
	increment: u64,
}

const MULTIPLIER: u64 = 6_364_136_223_846_793_005;

impl FloraRng {
	pub fn new(seed: u64) -> Self {
		let mut rng = Self { state: 0, increment: (seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) << 1) | 1 };
		rng.next_u32();
		rng.state = rng.state.wrapping_add(seed ^ 0x853c_49e6_748f_ea9b);
		rng.next_u32();
		rng
	}

	/// An independent stream for a numbered part (a frond, a leaf, a stem).
	pub fn fork(&self, salt: u32) -> Self {
		Self::new(self.state ^ (hash32(salt) as u64) << 17 ^ self.increment.rotate_left(29))
	}

	pub fn next_u32(&mut self) -> u32 {
		let old = self.state;
		self.state = old.wrapping_mul(MULTIPLIER).wrapping_add(self.increment);
		let shifted = (((old >> 18) ^ old) >> 27) as u32;
		let rotation = (old >> 59) as u32;
		shifted.rotate_right(rotation)
	}

	/// Uniform in [0, 1).
	pub fn unit(&mut self) -> f32 {
		(self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
	}

	/// Uniform in [low, high).
	pub fn range(&mut self, low: f32, high: f32) -> f32 {
		low + (high - low) * self.unit()
	}

	/// Uniform in [-1, 1).
	pub fn signed(&mut self) -> f32 {
		self.unit() * 2.0 - 1.0
	}

	pub fn chance(&mut self, probability: f32) -> bool {
		self.unit() < probability
	}

	/// Index in [0, count).
	pub fn below(&mut self, count: usize) -> usize {
		((self.unit() * count as f32) as usize).min(count.saturating_sub(1))
	}
}

/// Integer hash (Wellons' lowbias32).
pub fn hash32(mut value: u32) -> u32 {
	value ^= value >> 16;
	value = value.wrapping_mul(0x7feb_352d);
	value ^= value >> 15;
	value = value.wrapping_mul(0x846c_a68b);
	value ^ (value >> 16)
}

/// Hash of a value to [0, 1).
pub fn hash_unit(value: u32) -> f32 {
	(hash32(value) >> 8) as f32 * (1.0 / 16_777_216.0)
}
