//! The size of the workspace of a second, wider evaluation. The largest
//! allocation shows it, independent of the speed of the machine.
#![allow(unsafe_code, reason = "a global allocator needs it")]
#![allow(clippy::unwrap_used, reason = "literals in this file are valid")]

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

use numkit::{Context, Decimal};

thread_local! {
    /// Bytes in the largest allocation of this thread.
    static LARGEST: Cell<usize> = const { Cell::new(0) };
}

/// Record the size of each request.
struct Largest;

#[global_allocator]
static ALLOCATOR: Largest = Largest;

fn record(size: usize) {
    LARGEST.with(|n| n.set(n.get().max(size)));
}

// SAFETY: Each method forwards its arguments to the system allocator.
unsafe impl GlobalAlloc for Largest {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: The caller upholds the contract of this method.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        // SAFETY: The caller upholds the contract of this method.
        unsafe { System.dealloc(p, layout) }
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(size);
        // SAFETY: The caller upholds the contract of this method.
        unsafe { System.realloc(p, layout, size) }
    }
}

/// The logarithm splits off the power of ten, so the leading zeros of its
/// operand need no digits. They used to ask for 100,000, or 41 KB, and the
/// calls took seconds.
#[test]
fn leading_zeros_of_logarithms() {
    let nines = "9".repeat(70);
    type Function = fn(&mut Context, &Decimal, &Decimal) -> Decimal;
    let calls: [(Function, &str, &str); 5] = [
        (|c, x, y| c.pow(x, y), "4E-100000", "1.5"),
        (|c, x, y| c.pow(x, y), "4E-100000", "-1.5"),
        (|c, x, y| c.pow(x, y), &format!("{nines}E-100000"), "1100"),
        (|c, x, y| c.log_base(x, y), "1E-3000", "1E-100000"),
        (|c, x, y| c.log_base(x, y), "1E-100000", "1E-2000"),
    ];
    for (f, x, y) in calls {
        let (a, b) = (x.parse().unwrap(), y.parse().unwrap());
        let mut cx = Context::DEFAULT;
        LARGEST.set(0);
        let z = f(&mut cx, &a, &b);
        let bytes = LARGEST.get();
        assert!(z.is_finite() && bytes > 0, "{x} {y}");
        // A few hundred digits need less than 1 KB in one allocation, and
        // 100,000 digits need at least 41 KB.
        assert!(bytes < 4096, "{x} {y}: {bytes} bytes");
    }
}
