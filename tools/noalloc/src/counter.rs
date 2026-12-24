//! Allocation instrumentation for the single-threaded host probe only.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering},
};

/// Calls made since process startup.
static CALLS: AtomicUsize = AtomicUsize::new(0);

/// Live requested bytes and interval high-water mark for the kernel probe.
pub(super) static LIVE: AtomicUsize = AtomicUsize::new(0);
pub(super) static PEAK: AtomicUsize = AtomicUsize::new(0);

fn added(size: usize) {
    let old = LIVE.fetch_add(size, Ordering::Relaxed);
    PEAK.fetch_max(old.wrapping_add(size), Ordering::Relaxed);
}

/// Read the counter without allocating or acquiring a lock.
pub(super) fn calls() -> usize {
    CALLS.load(Ordering::Relaxed)
}

/// Forward allocation requests to the system allocator and count them.
#[derive(Debug)]
struct Counter;

#[global_allocator]
static GLOBAL: Counter = Counter;

// SAFETY: Every request is forwarded unchanged to the system allocator.
// The counter update cannot allocate, panic or change pointer provenance.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: The caller supplied a valid, nonzero allocation layout.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            added(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: The caller supplied a valid, nonzero allocation layout.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            added(layout.size());
        }
        p
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: System owns the block and the caller supplied its layout.
        let p = unsafe { System.realloc(ptr, layout, size) };
        if !p.is_null() {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            added(size);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: System owns the block and the caller supplied its layout.
        unsafe { System.dealloc(ptr, layout) }
    }
}
