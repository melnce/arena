//! Bit-identical scaled-column add for residual first-layer updates.
//!
//! `h[k] += scale * col[k]` for each output neuron `k`. Each neuron still
//! accumulates its inputs in sequential order; the vectorization is across
//! neurons, never across a reduction. Multiply then add (not FMA).

/// `h[k] += scale * col[k]` for every lane. `h` and `col` must have the same length.
#[inline]
pub fn add_scaled_col(h: &mut [f32], scale: f32, col: &[f32]) {
    debug_assert_eq!(h.len(), col.len());
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx") {
            unsafe { add_scaled_col_avx(h, scale, col) };
            return;
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        unsafe { add_scaled_col_simd128(h, scale, col) };
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    add_scaled_col_scalar(h, scale, col);
}

/// Scalar reference (mul then add). Tests compare SIMD against this.
#[inline]
pub fn add_scaled_col_scalar(h: &mut [f32], scale: f32, col: &[f32]) {
    let n = h.len().min(col.len());
    for k in 0..n {
        h[k] += scale * col[k];
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx")]
unsafe fn add_scaled_col_avx(h: &mut [f32], scale: f32, col: &[f32]) {
    use std::arch::x86_64::*;
    let n = h.len().min(col.len());
    let vs = _mm256_set1_ps(scale);
    let mut k = 0usize;
    while k + 8 <= n {
        let hv = _mm256_loadu_ps(h.as_ptr().add(k));
        let cv = _mm256_loadu_ps(col.as_ptr().add(k));
        let p = _mm256_mul_ps(vs, cv);
        let s = _mm256_add_ps(hv, p);
        _mm256_storeu_ps(h.as_mut_ptr().add(k), s);
        k += 8;
    }
    while k < n {
        h[k] += scale * col[k];
        k += 1;
    }
}

#[cfg(target_arch = "wasm32")]
#[target_feature(enable = "simd128")]
unsafe fn add_scaled_col_simd128(h: &mut [f32], scale: f32, col: &[f32]) {
    use core::arch::wasm32::*;
    let n = h.len().min(col.len());
    let vs = f32x4_splat(scale);
    let mut k = 0usize;
    while k + 4 <= n {
        let hv = v128_load(h.as_ptr().add(k) as *const v128);
        let cv = v128_load(col.as_ptr().add(k) as *const v128);
        let p = f32x4_mul(vs, cv);
        let s = f32x4_add(hv, p);
        v128_store(h.as_mut_ptr().add(k) as *mut v128, s);
        k += 4;
    }
    while k < n {
        h[k] += scale * col[k];
        k += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simd_matches_scalar_hidden_32_and_64() {
        for n in [8usize, 16, 32, 64, 65, 7] {
            let mut rng = n as u32 * 17 + 1;
            let col: Vec<f32> = (0..n)
                .map(|_| {
                    rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                    f32::from_bits(rng)
                })
                .collect();
            let mut a = vec![0.25f32; n];
            let mut b = a.clone();
            add_scaled_col_scalar(&mut a, -0.375, &col);
            add_scaled_col(&mut b, -0.375, &col);
            for i in 0..n {
                assert_eq!(a[i].to_bits(), b[i].to_bits(), "n={n} i={i}");
            }
        }
    }
}
