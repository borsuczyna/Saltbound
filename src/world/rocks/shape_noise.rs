//! CPU twin of `shaders/rocks/rock_noise.glsl`: integer-hashed 3D gradient noise and its fractal
//! sum, bit-for-bit the same lattice as the GPU bake so the collision surface of a rock follows
//! the lumps that are drawn. Only the parts the shape bake uses are ported (no footprint fading:
//! the bake evaluates with a footprint of zero).

use glam::{IVec3, Mat3, Vec3};

/// Rotation between octaves, the GLSL `mat3` constructor's columns.
const OCTAVE_ROTATION: Mat3 = Mat3::from_cols(
	Vec3::new(0.00, 0.80, 0.60),
	Vec3::new(-0.80, 0.36, -0.48),
	Vec3::new(-0.60, -0.48, 0.64),
);

/// PCG-style 3D hash (`rockHashPcg3`).
fn hash_pcg3(value: [u32; 3]) -> [u32; 3] {
	let mut v = value.map(|component| component.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
	v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
	v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
	v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
	v = v.map(|component| component ^ (component >> 16));
	v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
	v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
	v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
	v
}

/// Uniform random vector in [0, 1) for an integer lattice point (`rockHash3`).
pub fn hash3(lattice: IVec3) -> Vec3 {
	let hashed = hash_pcg3([lattice.x as u32, lattice.y as u32, lattice.z as u32]);
	Vec3::new(hashed[0] as f32, hashed[1] as f32, hashed[2] as f32) * (1.0 / 4_294_967_296.0)
}

/// Gradient noise with a quintic fade, roughly in [-1, 1] (`rockGradientNoise`).
pub fn gradient_noise(position: Vec3) -> f32 {
	let floor = position.floor();
	let lattice = floor.as_ivec3();
	let fraction = position - floor;
	let fade = fraction * fraction * fraction * (fraction * (fraction * 6.0 - 15.0) + 10.0);

	let mut corners = [0.0f32; 8];
	for (corner, value) in corners.iter_mut().enumerate() {
		let offset = IVec3::new((corner & 1) as i32, ((corner >> 1) & 1) as i32, ((corner >> 2) & 1) as i32);
		let gradient = hash3(lattice + offset) * 2.0 - 1.0;
		*value = gradient.dot(fraction - offset.as_vec3());
	}

	let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
	let bottom_front = mix(corners[0], corners[1], fade.x);
	let bottom_back = mix(corners[2], corners[3], fade.x);
	let top_front = mix(corners[4], corners[5], fade.x);
	let top_back = mix(corners[6], corners[7], fade.x);

	1.6 * mix(mix(bottom_front, bottom_back, fade.y), mix(top_front, top_back, fade.y), fade.z)
}

/// Fractal sum of `octaves` octaves starting at `wavelength` (`rockFbm` with a zero footprint).
pub fn fbm(position: Vec3, wavelength: f32, octaves: u32) -> f32 {
	let mut sum = 0.0;
	let mut amplitude = 1.0;
	let mut normalisation = 0.0;
	let mut point = position / wavelength;

	for _ in 0..octaves {
		sum += amplitude * gradient_noise(point);
		normalisation += amplitude;
		point = OCTAVE_ROTATION * point * 2.03 + Vec3::new(11.7, 3.1, 7.9);
		amplitude *= 0.5;
	}

	sum / normalisation
}
