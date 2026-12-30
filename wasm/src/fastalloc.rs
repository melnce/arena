//! Global allocator for the browser WASM build: size-class free lists (16-byte steps
//! up to 1 KiB) over a bump arena backed by the system allocator. Each instance is
//! single-threaded (no `atomics`); see the `compile_error!` in `lib.rs`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::UnsafeCell;

const STEP: usize = 16;
const MAX: usize = 1024;
const CLASSES: usize = MAX / STEP;
const CHUNK: usize = 1 << 16;

pub struct FastAlloc {
    free: UnsafeCell<[*mut u8; CLASSES]>,
    bump: UnsafeCell<(usize, usize)>,
    #[cfg(test)]
    refills: std::cell::Cell<usize>,
}

// SAFETY: WASM instances are single-threaded; this is not valid with `target_feature = "atomics"`.
unsafe impl Sync for FastAlloc {}

impl FastAlloc {
    pub const fn new() -> Self {
        Self {
            free: UnsafeCell::new([core::ptr::null_mut(); CLASSES]),
            bump: UnsafeCell::new((0, 0)),
            #[cfg(test)]
            refills: std::cell::Cell::new(0),
        }
    }

    #[cold]
    #[inline(never)]
    unsafe fn refill(&self, size: usize) -> *mut u8 {
        #[cfg(test)]
        self.refills.set(self.refills.get() + 1);

        let b = &mut *self.bump.get();
        let p = System.alloc(Layout::from_size_align_unchecked(CHUNK, STEP));
        if p.is_null() {
            return p;
        }
        b.0 = p as usize + size;
        b.1 = p as usize + CHUNK;
        p
    }
}

unsafe impl GlobalAlloc for FastAlloc {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let n = l.size();
        if n == 0 || n > MAX || l.align() > STEP {
            return System.alloc(l);
        }
        let c = (n - 1) / STEP;
        let head = &mut (*self.free.get())[c];
        let p = *head;
        if !p.is_null() {
            *head = *(p as *mut *mut u8);
            return p;
        }
        let size = (c + 1) * STEP;
        let b = &mut *self.bump.get();
        if b.0 + size <= b.1 {
            let p = b.0 as *mut u8;
            b.0 += size;
            return p;
        }
        self.refill(size)
    }

    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let n = l.size();
        if n == 0 || n > MAX || l.align() > STEP {
            return System.dealloc(p, l);
        }
        let c = (n - 1) / STEP;
        let head = &mut (*self.free.get())[c];
        *(p as *mut *mut u8) = *head;
        *head = p;
    }

    #[inline]
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let n = l.size();
        if n > MAX && new > MAX && l.align() <= STEP {
            return System.realloc(p, l, new);
        }
        if n > 0 && new > 0 && n <= MAX && new <= MAX && (n - 1) / STEP == (new - 1) / STEP {
            return p;
        }
        let nl = Layout::from_size_align_unchecked(new, l.align());
        let q = self.alloc(nl);
        if !q.is_null() {
            core::ptr::copy_nonoverlapping(p, q, if n < new { n } else { new });
            self.dealloc(p, l);
        }
        q
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::GlobalAlloc;

    struct Live {
        ptr: *mut u8,
        layout: Layout,
        tag: u32,
    }

    impl Live {
        unsafe fn write_pattern(&self) {
            let bytes = std::slice::from_raw_parts_mut(self.ptr, self.layout.size());
            for (i, b) in bytes.iter_mut().enumerate() {
                *b = ((self.tag as usize + i) % 251) as u8;
            }
        }

        unsafe fn check_pattern(&self) {
            let bytes = std::slice::from_raw_parts(self.ptr, self.layout.size());
            for (i, &b) in bytes.iter().enumerate() {
                let want = ((self.tag as usize + i) % 251) as u8;
                assert_eq!(b, want, "corrupt block tag={} offset={}", self.tag, i);
            }
        }

        unsafe fn check_aligned(&self) {
            assert_eq!(self.ptr as usize % self.layout.align(), 0);
        }
    }

    struct Rng(u64);

    impl Rng {
        fn new(seed: u64) -> Self {
            Self(seed)
        }

        fn next_u32(&mut self) -> u32 {
            // LCG
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
            (self.0 >> 32) as u32
        }

        fn usize(&mut self, max_exclusive: usize) -> usize {
            if max_exclusive <= 1 {
                return 0;
            }
            (self.next_u32() as usize) % max_exclusive
        }
    }

    const ALIGNS: [usize; 5] = [1, 4, 8, 16, 64];

    fn biased_size(rng: &mut Rng) -> usize {
        if rng.next_u32().is_multiple_of(8) {
            const EDGE: [usize; 5] = [16, 17, 1008, 1024, 1025];
            EDGE[rng.usize(EDGE.len())]
        } else {
            1 + rng.usize(5000)
        }
    }

    fn layout_for(size: usize, align: usize) -> Layout {
        let align = align.max(1);
        let padded = (size + align - 1) & !(align - 1);
        Layout::from_size_align(padded.max(align), align).expect("valid layout")
    }

    #[test]
    fn random_alloc_stress() {
        let alloc = FastAlloc::new();
        let mut rng = Rng::new(0x000f_a57a_110c_2026);
        let mut live: Vec<Live> = Vec::new();
        let mut next_tag: u32 = 1;

        for step in 0..200_000 {
            let op = rng.usize(100);
            if op < 40 && live.len() < 3000 {
                // alloc
                let size = biased_size(&mut rng);
                let align = ALIGNS[rng.usize(ALIGNS.len())];
                let layout = layout_for(size, align);
                let ptr = unsafe { GlobalAlloc::alloc(&alloc, layout) };
                assert!(!ptr.is_null(), "alloc failed step={} size={}", step, size);
                let block = Live {
                    ptr,
                    layout,
                    tag: next_tag,
                };
                next_tag += 1;
                unsafe {
                    block.check_aligned();
                    block.write_pattern();
                }
                live.push(block);
            } else if op < 75 && !live.is_empty() {
                // realloc
                let i = rng.usize(live.len());
                unsafe {
                    live[i].check_pattern();
                }
                let old = live[i].layout;
                let new_size = biased_size(&mut rng);
                let new_layout = layout_for(new_size, old.align());
                let old_ptr = live[i].ptr;
                let copy_len = usize::min(old.size(), new_layout.size());
                let saved = unsafe { std::slice::from_raw_parts(old_ptr, copy_len).to_vec() };
                let new_ptr =
                    unsafe { GlobalAlloc::realloc(&alloc, old_ptr, old, new_layout.size()) };
                assert!(!new_ptr.is_null());
                let new_bytes = unsafe { std::slice::from_raw_parts(new_ptr, copy_len) };
                assert_eq!(saved, new_bytes, "realloc lost data step={}", step);
                live[i].ptr = new_ptr;
                live[i].layout = new_layout;
                unsafe {
                    live[i].check_aligned();
                    live[i].write_pattern();
                }
            } else if !live.is_empty() {
                // dealloc
                let i = rng.usize(live.len());
                let block = live.swap_remove(i);
                unsafe {
                    block.check_pattern();
                    GlobalAlloc::dealloc(&alloc, block.ptr, block.layout);
                }
            }

            // occasional overlap sanity on a sample of live blocks
            if step % 500 == 0 {
                for (a, b) in live.iter().enumerate() {
                    unsafe {
                        b.check_pattern();
                        b.check_aligned();
                    }
                    for c in (a + 1)..live.len().min(a + 8) {
                        let la = live[a].layout.size();
                        let lb = live[c].layout.size();
                        let pa = live[a].ptr as usize;
                        let pb = live[c].ptr as usize;
                        let overlap = pa < pb + lb && pb < pa + la;
                        assert!(!overlap, "blocks {} and {} overlap", a, c);
                    }
                }
            }
        }

        for block in live {
            unsafe {
                block.check_pattern();
                GlobalAlloc::dealloc(&alloc, block.ptr, block.layout);
            }
        }
    }

    #[test]
    fn reuse_without_extra_chunks() {
        let alloc = FastAlloc::new();
        let layout = Layout::from_size_align(200, 8).unwrap();

        let mut ptrs: Vec<*mut u8> = Vec::with_capacity(1000);
        for _ in 0..1000 {
            let p = unsafe { GlobalAlloc::alloc(&alloc, layout) };
            assert!(!p.is_null());
            ptrs.push(p);
        }
        for p in ptrs.drain(..) {
            unsafe { GlobalAlloc::dealloc(&alloc, p, layout) };
        }
        let after_one = alloc.refills.get();
        assert!(
            after_one >= 1,
            "first round should allocate at least one chunk"
        );

        for _round in 1..1000 {
            for _ in 0..1000 {
                let p = unsafe { GlobalAlloc::alloc(&alloc, layout) };
                assert!(!p.is_null());
                ptrs.push(p);
            }
            for p in ptrs.drain(..) {
                unsafe { GlobalAlloc::dealloc(&alloc, p, layout) };
            }
        }
        let after_all = alloc.refills.get();
        assert_eq!(
            after_all, after_one,
            "1000 reuse rounds should not grow bump arena past first round"
        );
    }
}
