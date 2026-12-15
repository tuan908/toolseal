//! Single-threaded fingerprint kernel benchmark; allocator tracking is benchmark-only.

#![allow(unexpected_cfgs)]

use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

use serde_json::{Value, json};

struct Tracked;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: All allocation operations are forwarded to System with the original
// pointer and layout. The atomics track requested bytes and do not allocate.
unsafe impl GlobalAlloc for Tracked {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            let current = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(current, Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, old: Layout, new_size: usize) -> *mut u8 {
        let result = unsafe { System.realloc(ptr, old, new_size) };
        if !result.is_null() {
            if new_size >= old.size() {
                let current =
                    LIVE.fetch_add(new_size - old.size(), Relaxed) + new_size - old.size();
                PEAK.fetch_max(current, Relaxed);
            } else {
                LIVE.fetch_sub(old.size() - new_size, Relaxed);
            }
        }
        result
    }
}

#[global_allocator]
static ALLOC: Tracked = Tracked;

#[cfg(not(benchmark_borrowed))]
use toolseal::fingerprint_tools as fingerprint;
#[cfg(benchmark_borrowed)]
use toolseal::fingerprint_values as fingerprint;

fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .expect("catalog size")
        .parse()
        .unwrap();
    let tools: Vec<Value> = (0..count)
        .rev()
        .map(|i| {
            json!({
                "name": format!("tool_{i:06}"),
                "description": "An example capability with a long declaration ".repeat(10),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "left": {"type": "string", "description": "read only".repeat(30)},
                        "right": {"type": "string", "description": "read only".repeat(30)}
                    },
                    "required": ["right", "left"]
                }
            })
        })
        .collect();
    black_box(fingerprint(&tools).unwrap());
    let mut samples = Vec::with_capacity(15);
    let mut digest = None;
    for _ in 0..15 {
        let entry = LIVE.load(Relaxed);
        PEAK.store(entry, Relaxed);
        let start = Instant::now();
        let result = black_box(fingerprint(black_box(&tools)).unwrap());
        let us = start.elapsed().as_micros();
        let peak = PEAK.load(Relaxed) - entry;
        samples.push(json!({"us": us, "peak_extra_bytes": peak}));
        if let Some(previous) = &digest {
            assert_eq!(&result.digest, previous);
        }
        digest = Some(result.digest);
    }
    println!(
        "{}",
        json!({"digest": digest, "tools": count, "samples": samples})
    );
}
