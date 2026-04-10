//! valka-alloc — memory allocation primitives. Zero external dependencies.

#![deny(unsafe_op_in_unsafe_fn)]

use std::alloc::{alloc, dealloc, Layout};
use std::cell::RefCell;
use std::mem::{align_of, size_of};
use std::ptr::NonNull;

// ─── Arena ────────────────────────────────────────────────────────────────────

const DEFAULT_CHUNK: usize = 4 * 1024 * 1024; // 4 MiB
const ALIGN: usize = 16;

struct Chunk {
    data: NonNull<u8>,
    layout: Layout,
    used: usize,
    cap: usize,
}

impl Chunk {
    fn new(cap: usize) -> Option<Self> {
        let layout = Layout::from_size_align(cap, ALIGN).ok()?;
        let raw = unsafe { alloc(layout) };
        Some(Chunk { data: NonNull::new(raw)?, layout, used: 0, cap })
    }
    fn try_alloc(&mut self, size: usize, align: usize) -> Option<*mut u8> {
        let base = self.data.as_ptr() as usize;
        let aligned = align_up(base + self.used, align);
        let new_used = aligned.checked_add(size)? - base;
        if new_used > self.cap { return None; }
        self.used = new_used;
        Some(aligned as *mut u8)
    }
    fn reset(&mut self) { self.used = 0; }
}

impl Drop for Chunk {
    fn drop(&mut self) { unsafe { dealloc(self.data.as_ptr(), self.layout) } }
}

struct ArenaInner {
    full: Vec<Chunk>,
    current: Option<Chunk>,
    chunk_size: usize,
    allocated: usize,
}

impl ArenaInner {
    fn alloc_raw(&mut self, size: usize, align: usize) -> *mut u8 {
        if size == 0 { return align as *mut u8; }
        if let Some(ref mut c) = self.current {
            if let Some(p) = c.try_alloc(size, align) {
                self.allocated += size;
                return p;
            }
        }
        if let Some(full) = self.current.take() { self.full.push(full); }
        let cap = self.chunk_size.max(size.saturating_add(align - 1));
        let mut c = Chunk::new(cap).expect("OOM");
        let p = c.try_alloc(size, align).unwrap();
        self.allocated += size;
        self.current = Some(c);
        p
    }
}

/// Single-threaded bump allocator. Allocate many objects cheaply,
/// free everything in O(1) with `reset()`.
pub struct Arena { inner: RefCell<ArenaInner> }

impl Arena {
    pub fn new() -> Self { Self::with_chunk(DEFAULT_CHUNK) }
    pub fn with_chunk(n: usize) -> Self {
        Arena { inner: RefCell::new(ArenaInner {
            full: Vec::new(), current: None, chunk_size: n, allocated: 0,
        })}
    }
    pub fn alloc<T>(&self, v: T) -> &mut T {
        let p = self.inner.borrow_mut().alloc_raw(size_of::<T>(), align_of::<T>());
        unsafe { let tp = p as *mut T; tp.write(v); &mut *tp }
    }
    pub fn alloc_bytes(&self, data: &[u8]) -> &mut [u8] {
        if data.is_empty() { return &mut []; }
        let p = self.inner.borrow_mut().alloc_raw(data.len(), 1);
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                 std::slice::from_raw_parts_mut(p, data.len()) }
    }
    pub fn alloc_str(&self, s: &str) -> &str {
        unsafe { std::str::from_utf8_unchecked(self.alloc_bytes(s.as_bytes())) }
    }
    pub fn reset(&mut self) {
        let i = self.inner.get_mut();
        for c in &mut i.full { c.reset(); }
        if let Some(ref mut c) = i.current { c.reset(); }
        i.allocated = 0;
        if i.current.is_none() { i.current = i.full.pop(); }
    }
    pub fn allocated(&self) -> usize { self.inner.borrow().allocated }
}

impl Default for Arena { fn default() -> Self { Self::new() } }

#[inline(always)]
fn align_up(addr: usize, align: usize) -> usize {
    debug_assert!(align.is_power_of_two());
    (addr.wrapping_add(align - 1)) & !(align - 1)
}

// ─── Tests ────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn basic() {
        let a = Arena::new();
        assert_eq!(*a.alloc(42u32), 42);
        assert_eq!(a.alloc_str("hello"), "hello");
    }
    #[test] fn alignment() {
        let a = Arena::new();
        let _ = a.alloc(1u8);
        assert_eq!(a.alloc(0u64) as *mut u64 as usize % 8, 0);
    }
    #[test] fn cross_chunk() {
        let a = Arena::with_chunk(64);
        let v: Vec<_> = (0u64..128).map(|i| a.alloc(i)).collect();
        for (i, x) in v.iter().enumerate() { assert_eq!(**x, i as u64); }
    }
    #[test] fn reset_reuse() {
        let mut a = Arena::with_chunk(64);
        for _ in 0..32 { a.alloc(0u64); }
        let chunks = { let i = a.inner.borrow(); i.full.len() + i.current.is_some() as usize };
        a.reset();
        assert_eq!(a.allocated(), 0);
        let chunks2 = { let i = a.inner.borrow(); i.full.len() + i.current.is_some() as usize };
        assert_eq!(chunks, chunks2);
    }
}
