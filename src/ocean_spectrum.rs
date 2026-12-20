//! JONSWAP ocean spectrum -> h0 texture data for the GPU FFT ocean (3 cascades of 256x256).
//! Pure std, no dependencies.
//!
//! Layout: index = cascade*N*N + y*N + x, entry = [h0.re, h0.im, conj(h0(-k)).re, conj(h0(-k)).im]
//! on the fft-shifted grid kx = 2*pi*(x-N/2)/L, kz = 2*pi*(y-N/2)/L. Row/column 0 (the unpaired Nyquist
//! line) is zeroed so h0(-k) always exists.
//!
//! Amplitude: h~(k,t) = h0 e^{iwt} + conj(h0(-k)) e^{-iwt}. The height variance is then
//! sum_k E|h~|^2 = 2*sum_k E|h0|^2, so to reproduce the spectrum variance sum Psi(k) dk^2 we need
//! E|h0|^2 = Psi dk^2 / 2, i.e. h0 = (xi_r + i xi_i)/2 * sqrt(Psi dk^2) (the usual 1/sqrt2 times a second
//! 1/sqrt2 for the two conjugate halves).

use std::f32::consts::PI;

pub const N: usize = 256;
const G: f32 = 9.81;

// ---- RNG: PCG hash, deterministic per (seed, cascade, x, y) ----
fn pcg(mut v: u32) -> u32 {
    v = v.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((v >> ((v >> 28) + 4)) ^ v).wrapping_mul(277803737);
    (w >> 22) ^ w
}
fn rand01(state: &mut u32) -> f32 {
    *state = pcg(*state);
    ((*state >> 8) as f32 + 0.5) / 16777216.0
}
fn gauss2(state: &mut u32) -> (f32, f32) {
    let u1 = rand01(state);
    let u2 = rand01(state);
    let r = (-2.0 * u1.ln()).sqrt();
    (r * (2.0 * PI * u2).cos(), r * (2.0 * PI * u2).sin())
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Lanczos ln(Gamma(x)), x > 0.
fn ln_gamma(x: f64) -> f64 {
    const C: [f64; 8] = [
        676.5203681218851, -1259.1392167224028, 771.32342877765313, -176.61502916214059,
        12.507343278686905, -0.13857109526572012, 9.9843695780195716e-6, 1.5056327351493116e-7,
    ];
    let x = x - 1.0;
    let mut a = 0.99999999999980993;
    let t = x + 7.5;
    for (i, c) in C.iter().enumerate() {
        a += c / (x + i as f64 + 1.0);
    }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// Per-cascade band weight w_c(|k|) in [0,1] (amplitude). Power-complementary crossfade (w_{c-1}^2 + w_c^2 = 1)
/// so no wavenumber is counted twice: cascade c-1 fades out and cascade c fades in over
/// [0.4, 0.8] * kNyquist_{c-1} (kNyquist = pi*N/L). The last cascade fades out radially over
/// [0.8, 1.0] * its own Nyquist; the first cascade has no lower limit. Waves below a cascade's
/// fundamental are therefore only represented by the coarser (longer-tile) cascade.
fn band_weight(c: usize, k: f32, lens: &[f32; 3]) -> f32 {
    let kn = |i: usize| PI * N as f32 / lens[i];
    let mut w2 = 1.0;
    // fade-in against previous cascade
    if c > 0 {
        let t = smoothstep(0.4 * kn(c - 1), 0.8 * kn(c - 1), k);
        w2 *= (0.5 * PI * t).sin().powi(2);
    }
    // fade-out toward next cascade (or hard Nyquist limit for the last)
    if c < 2 {
        let t = smoothstep(0.4 * kn(c), 0.8 * kn(c), k);
        w2 *= (0.5 * PI * t).cos().powi(2);
    } else {
        w2 *= 1.0 - smoothstep(0.8 * kn(c), 1.0 * kn(c), k);
    }
    w2.sqrt()
}

/// JONSWAP one-sided wavenumber spectrum S(k) [m^3] (fetch-limited, gamma = 3.3), with a capillary cutoff.
fn jonswap_k(k: f32, u: f32, fetch: f32) -> f32 {
    let w = (G * k).sqrt();
    let alpha = 0.076 * (u * u / (fetch * G)).powf(0.22);
    let wp = 22.0 * (G * G / (u * fetch)).powf(1.0 / 3.0); // fetch-limited peak angular frequency
    let sigma = if w <= wp { 0.07 } else { 0.09 };
    let r = (-(w - wp).powi(2) / (2.0 * sigma * sigma * wp * wp)).exp();
    let s_w = alpha * G * G / w.powi(5) * (-1.25 * (wp / w).powi(4)).exp() * 3.3f32.powf(r);
    // dw/dk = g/(2w) for deep water
    let s_k = s_w * G / (2.0 * w);
    // capillary / viscous cutoff (wavelengths under ~2 cm vanish)
    let l = 0.004f32;
    s_k * (-(k * l).powi(2)).exp()
}

/// Longuet-Higgins / Mitsuyasu spreading D(theta) = Gamma cos^{2s}(theta/2), normalized over the circle.
/// s follows Hasselmann: s_p (k/kp)^mu, mu=5 below / -2.5 above the peak (broader at high k).
fn spread(theta: f32, k: f32, kp: f32) -> f32 {
    // Narrow spreading (reference: long-crested sea, cos^2s with s >= 10 near the peak); the short chop
    // stays moderately directional instead of turning isotropic.
    let sp = 16.0f32;
    let s = (sp * (k / kp).powf(if k < kp { 5.0 } else { -2.5 })).clamp(6.0, 40.0);
    let c = (0.5 * theta).cos().max(0.0);
    let s64 = s as f64;
    // integral_{-pi}^{pi} cos^{2s}(t/2) dt = 2 sqrt(pi) Gamma(s+1/2)/Gamma(s+1)
    let norm = 2.0 * std::f64::consts::PI.sqrt() * (ln_gamma(s64 + 0.5) - ln_gamma(s64 + 1.0)).exp();
    (c.powf(2.0 * s) as f64 / norm) as f32
}

pub fn generate_h0(
    cascade_lengths: [f32; 3],
    wind_speed: f32,
    wind_dir_rad: f32,
    fetch_m: f32,
    seed: u32,
) -> Vec<[f32; 4]> {
    let u = wind_speed.max(0.5);
    let fetch = fetch_m.max(100.0);
    let wp = 22.0 * (G * G / (u * fetch)).powf(1.0 / 3.0);
    let kp = wp * wp / G;

    let mut out = vec![[0.0f32; 4]; 3 * N * N];
    let mut h0 = vec![[0.0f32; 2]; N * N];
    for c in 0..3 {
        let l = cascade_lengths[c];
        let dk = 2.0 * PI / l;
        for y in 0..N {
            for x in 0..N {
                let mut v = [0.0f32; 2];
                if x != 0 && y != 0 {
                    let kx = dk * (x as f32 - (N / 2) as f32);
                    let kz = dk * (y as f32 - (N / 2) as f32);
                    let k = (kx * kx + kz * kz).sqrt();
                    if k > 1e-6 {
                        let wgt = band_weight(c, k, &cascade_lengths);
                        if wgt > 0.0 {
                            let theta = kz.atan2(kx) - wind_dir_rad;
                            // Psi(kx,kz) = S(k) D(theta) / k  (polar -> cartesian)
                            let psi = jonswap_k(k, u, fetch) * spread(theta, k, kp) / k;
                            let var = psi * dk * dk * wgt * wgt;
                            let mut st = pcg(seed ^ pcg((c as u32) << 24 ^ (y as u32) << 12 ^ x as u32).wrapping_add(0x9E3779B9));
                            let (gr, gi) = gauss2(&mut st);
                            let a = 0.5 * var.sqrt();
                            v = [gr * a, gi * a];
                        }
                    }
                }
                h0[y * N + x] = v;
            }
        }
        for y in 0..N {
            for x in 0..N {
                let a = h0[y * N + x];
                // -k index in the shifted grid is (N-x, N-y); row/col 0 are zero so it always exists
                let b = if x != 0 && y != 0 { h0[(N - y) * N + (N - x)] } else { [0.0; 2] };
                out[c * N * N + y * N + x] = [a[0], a[1], b[0], -b[1]];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hs_plausible() {
        let d = generate_h0([400.0, 80.0, 16.0], 5.5, 0.4, 20000.0, 1234);
        assert_eq!(d.len(), 3 * N * N);
        // variance of h(x,t) = sum_k (|h0(k)|^2 + |h0(-k)|^2) (time averaged)
        let mut var = 0.0f64;
        let mut per = [0.0f64; 3];
        for (i, e) in d.iter().enumerate() {
            let p = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2] + e[3] * e[3]) as f64;
            var += p;
            per[i / (N * N)] += p;
        }
        let hs = 4.0 * var.sqrt();
        println!("Hs = {hs:.3} m, per-cascade variance {per:?}");
        assert!(hs > 0.2 && hs < 0.7, "Hs {hs}");
        assert!(d.iter().all(|e| e.iter().all(|v| v.is_finite())));
        // determinism
        assert_eq!(d[12345], generate_h0([400.0, 80.0, 16.0], 5.5, 0.4, 20000.0, 1234)[12345]);
    }
}
