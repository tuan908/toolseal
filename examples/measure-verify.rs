#![allow(unexpected_cfgs)]

use serde_json::{Value, json};
use std::{hint::black_box, time::Instant};
use toolseal::create_lock;
#[cfg(not(benchmark_prepared))]
use toolseal::verify_lock;

fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .expect("tool count")
        .parse()
        .unwrap();
    let baseline: Vec<Value> = (0..count)
        .map(|i| {
            json!({
                "name":format!("tool_{i:08}"),
                "description":"Read an authorized file to show its published contents. ".repeat(8),
                "inputSchema": {"type":"object", "properties": {
                    "root":{"type":"string","description":"workspace relative".repeat(20)},
                    "path":{"type":"string","description":"file relative".repeat(20)}
                }, "required":["path","root"]}
            })
        })
        .collect();
    let lock = create_lock(&baseline).unwrap();
    // Independent allocations model parsing a new response rather than comparing it to itself.
    let observed: Vec<Value> =
        serde_json::from_str(&serde_json::to_string(&baseline).unwrap()).unwrap();
    #[cfg(benchmark_prepared)]
    let start_prepare = Instant::now();
    #[cfg(benchmark_prepared)]
    let prepared = toolseal::PreparedLock::new(&lock).unwrap();
    #[cfg(benchmark_prepared)]
    let setup_us = start_prepare.elapsed().as_micros();
    #[cfg(not(benchmark_prepared))]
    let setup_us = 0_u128;
    let mut samples = Vec::with_capacity(31);
    for _ in 0..32 {
        let start = Instant::now();
        #[cfg(not(benchmark_prepared))]
        let outcome = verify_lock(black_box(&lock), black_box(&observed)).unwrap();
        #[cfg(benchmark_prepared)]
        let outcome = black_box(&prepared).verify(black_box(&observed)).unwrap();
        let elapsed = start.elapsed().as_micros();
        assert!(outcome.matches);
        assert_eq!(outcome.observed_fingerprint, lock.fingerprint);
        samples.push(elapsed);
    }
    println!(
        "{}",
        json!({"tools": count, "setup_us": setup_us, "samples_us": &samples[1..],
        "fingerprint": lock.fingerprint})
    );
}
