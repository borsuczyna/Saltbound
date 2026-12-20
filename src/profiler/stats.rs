//! Summary statistics of a window of samples: minimum, mean, maximum and 99th percentile.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
	pub min: f32,
	pub avg: f32,
	pub max: f32,
	pub p99: f32,
	pub count: usize,
}

impl Summary {
	/// Summarises `samples`; `scratch` is reused for the percentile selection.
	pub fn of(samples: &[f32], scratch: &mut Vec<f32>) -> Self {
		if samples.is_empty() {
			return Self::default();
		}

		let mut min = f32::INFINITY;
		let mut max = f32::NEG_INFINITY;
		let mut sum = 0.0f64;
		for &value in samples {
			min = min.min(value);
			max = max.max(value);
			sum += value as f64;
		}

		scratch.clear();
		scratch.extend_from_slice(samples);
		Self {
			min,
			avg: (sum / samples.len() as f64) as f32,
			max,
			p99: percentile(scratch, 0.99),
			count: samples.len(),
		}
	}
}

/// Nearest-rank percentile (`fraction` in 0..=1). Reorders `values`; 0 for an empty slice.
pub fn percentile(values: &mut [f32], fraction: f32) -> f32 {
	if values.is_empty() {
		return 0.0;
	}

	let rank = (fraction.clamp(0.0, 1.0) * values.len() as f32).ceil() as usize;
	let index = rank.clamp(1, values.len()) - 1;
	let (_, value, _) = values.select_nth_unstable_by(index, |a, b| a.total_cmp(b));
	*value
}

#[cfg(test)]
mod tests {
	use super::{percentile, Summary};

	#[test]
	fn nearest_rank_percentiles() {
		let mut values: Vec<f32> = (1..=100).rev().map(|value| value as f32).collect();

		assert_eq!(percentile(&mut values, 0.99), 99.0);
		assert_eq!(percentile(&mut values, 0.5), 50.0);
		assert_eq!(percentile(&mut values, 1.0), 100.0);
		assert_eq!(percentile(&mut values, 0.0), 1.0);
		assert_eq!(percentile(&mut [], 0.99), 0.0);
	}

	#[test]
	fn summary_of_a_spike() {
		let mut samples = vec![10.0f32; 199];
		samples.push(50.0);
		let summary = Summary::of(&samples, &mut Vec::new());

		assert_eq!(summary.min, 10.0);
		assert_eq!(summary.max, 50.0);
		assert_eq!(summary.p99, 10.0);
		assert!((summary.avg - 10.2).abs() < 1.0e-4);
		assert_eq!(summary.count, 200);
	}

	#[test]
	fn summary_of_nothing() {
		assert_eq!(Summary::of(&[], &mut Vec::new()), Summary::default());
	}
}
