//! Fixed-capacity ring buffer of per-frame samples (oldest values are overwritten).

#[derive(Clone)]
pub struct Ring<T: Copy + Default> {
	data: Vec<T>,
	head: usize,
	len: usize,
}

impl<T: Copy + Default> Ring<T> {
	pub fn new(capacity: usize) -> Self {
		Self { data: vec![T::default(); capacity.max(1)], head: 0, len: 0 }
	}

	pub fn capacity(&self) -> usize {
		self.data.len()
	}

	pub fn len(&self) -> usize {
		self.len
	}

	pub fn is_empty(&self) -> bool {
		self.len == 0
	}

	pub fn clear(&mut self) {
		self.head = 0;
		self.len = 0;
	}

	pub fn push(&mut self, value: T) {
		self.data[self.head] = value;
		self.head = (self.head + 1) % self.data.len();
		self.len = (self.len + 1).min(self.data.len());
	}

	/// `age` 0 is the newest value, 1 the one before it, and so on.
	pub fn from_end(&self, age: usize) -> Option<T> {
		if age >= self.len {
			return None;
		}
		let capacity = self.data.len();
		Some(self.data[(self.head + capacity - 1 - age) % capacity])
	}

	/// The newest `count` values (or fewer), oldest first.
	pub fn latest(&self, count: usize) -> impl Iterator<Item = T> + '_ {
		let count = count.min(self.len);
		(0..count).rev().filter_map(move |age| self.from_end(age))
	}

	/// The newest `count` values (or fewer), oldest first, copied into `out`.
	pub fn copy_latest(&self, count: usize, out: &mut Vec<T>) {
		out.clear();
		out.extend(self.latest(count));
	}
}

#[cfg(test)]
mod tests {
	use super::Ring;

	#[test]
	fn keeps_the_newest_values_in_order() {
		let mut ring = Ring::new(3);
		for value in 1..=5 {
			ring.push(value);
		}

		assert_eq!(ring.len(), 3);
		assert_eq!(ring.latest(10).collect::<Vec<i32>>(), vec![3, 4, 5]);
		assert_eq!(ring.latest(2).collect::<Vec<i32>>(), vec![4, 5]);
		assert_eq!(ring.from_end(0), Some(5));
		assert_eq!(ring.from_end(2), Some(3));
		assert_eq!(ring.from_end(3), None);
	}

	#[test]
	fn partially_filled_and_cleared() {
		let mut ring = Ring::new(8);
		ring.push(1.0f32);
		ring.push(2.0);

		assert_eq!(ring.latest(8).collect::<Vec<f32>>(), vec![1.0, 2.0]);

		ring.clear();
		assert!(ring.is_empty());
		assert_eq!(ring.from_end(0), None);
	}
}
