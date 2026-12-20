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

/// Sparse first-layer sum: for each `(i, d)` in `items`, `h[k] += d * cols[i * hidden + k]`.
/// Lanes stay independent; every lane adds the same terms in the same order. Multiply then add, no FMA.
#[inline]
pub fn accumulate(h: &mut [f32], items: &[(u32, f32)], cols: &[f32]) {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx") {
            unsafe { accumulate_avx(h, items, cols) };
            return;
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        unsafe { accumulate_simd128(h, items, cols) };
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    accumulate_scalar(h, items, cols);
}

/// Scalar reference. Tests compare AVX / simd128 against this.
pub fn accumulate_scalar(h: &mut [f32], items: &[(u32, f32)], cols: &[f32]) {
    let hidden = h.len();
    for &(i, d) in items {
        let c = &cols[i as usize * hidden..(i as usize + 1) * hidden];
        for (a, b) in h.iter_mut().zip(c) {
            let p = d * *b;
            *a += p;
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx")]
unsafe fn accumulate_avx(h: &mut [f32], items: &[(u32, f32)], cols: &[f32]) {
    use std::arch::x86_64::*;
    let hidden = h.len();
    let mut k = 0usize;
    macro_rules! block {
        ($($r:ident $o:expr),*) => {{
            $(let mut $r = _mm256_loadu_ps(h.as_ptr().add(k + $o));)*
            for &(i, d) in items {
                debug_assert!((i as usize + 1) * hidden <= cols.len());
                let s = _mm256_set1_ps(d);
                let c = cols.as_ptr().add(i as usize * hidden + k);
                $($r = _mm256_add_ps($r, _mm256_mul_ps(s, _mm256_loadu_ps(c.add($o))));)*
            }
            $(_mm256_storeu_ps(h.as_mut_ptr().add(k + $o), $r);)*
        }};
    }
    while k + 64 <= hidden {
        block!(a0 0, a1 8, a2 16, a3 24, a4 32, a5 40, a6 48, a7 56);
        k += 64;
    }
    while k + 32 <= hidden {
        block!(a0 0, a1 8, a2 16, a3 24);
        k += 32;
    }
    while k + 8 <= hidden {
        block!(a0 0);
        k += 8;
    }
    while k < hidden {
        for &(i, d) in items {
            h[k] += d * cols[i as usize * hidden + k];
        }
        k += 1;
    }
}

/// AVX path when the chip has it. Returns whether it ran.
pub fn accumulate_avx_if_available(h: &mut [f32], items: &[(u32, f32)], cols: &[f32]) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx") {
            unsafe { accumulate_avx(h, items, cols) };
            return true;
        }
    }
    let _ = (h, items, cols);
    false
}

#[cfg(target_arch = "wasm32")]
#[target_feature(enable = "simd128")]
unsafe fn accumulate_simd128(h: &mut [f32], items: &[(u32, f32)], cols: &[f32]) {
    use core::arch::wasm32::*;
    let hidden = h.len();
    let mut k = 0usize;
    macro_rules! block4 {
        ($($r:ident $o:expr),*) => {{
            $(let mut $r = v128_load(h.as_ptr().add(k + $o) as *const v128);)*
            for &(i, d) in items {
                let s = f32x4_splat(d);
                let c = cols.as_ptr().add(i as usize * hidden + k);
                $($r = f32x4_add($r, f32x4_mul(s, v128_load(c.add($o) as *const v128)));)*
            }
            $(v128_store(h.as_mut_ptr().add(k + $o) as *mut v128, $r);)*
        }};
    }
    // 8 registers × 4 lanes = 32 lanes held over the whole list.
    while k + 32 <= hidden {
        block4!(a0 0, a1 4, a2 8, a3 12, a4 16, a5 20, a6 24, a7 28);
        k += 32;
    }
    while k + 4 <= hidden {
        block4!(a0 0);
        k += 4;
    }
    while k < hidden {
        for &(i, d) in items {
            h[k] += d * cols[i as usize * hidden + k];
        }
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

    fn items_for(n: usize, n_items: usize) -> (Vec<(u32, f32)>, Vec<f32>) {
        let n_cols = 64.max(n_items.max(1));
        let cols: Vec<f32> = (0..n_cols * n)
            .map(|i| ((i as i32 % 17) - 8) as f32 * 0.125)
            .collect();
        let items: Vec<(u32, f32)> = (0..n_items)
            .map(|i| ((i % n_cols) as u32, ((i as i32 % 9) - 4) as f32 * 0.25))
            .collect();
        (items, cols)
    }

    #[test]
    fn accumulate_matches_scalar_hidden_and_list_sizes() {
        for hidden in [7usize, 8, 32, 64, 65] {
            for n_items in [0usize, 1, 300] {
                let (items, cols) = items_for(hidden, n_items);
                let mut a = vec![0.125f32; hidden];
                let mut b = a.clone();
                accumulate_scalar(&mut a, &items, &cols);
                accumulate(&mut b, &items, &cols);
                for i in 0..hidden {
                    assert_eq!(
                        a[i].to_bits(),
                        b[i].to_bits(),
                        "hidden={hidden} n={n_items} i={i}"
                    );
                }
                let mut c = vec![0.125f32; hidden];
                if accumulate_avx_if_available(&mut c, &items, &cols) {
                    for i in 0..hidden {
                        assert_eq!(
                            a[i].to_bits(),
                            c[i].to_bits(),
                            "avx hidden={hidden} n={n_items} i={i}"
                        );
                    }
                }
            }
        }
    }
}
