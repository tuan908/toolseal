# ToolSeal performance benchmark

Compare main at `990beef06f054232c43ad352aa7cbe0a6829d14e` with this patch.
Build both with `cargo build --release --locked` on the same computer.
The benchmark requires Linux, Python 3, and a C compiler.

```sh
python3 scripts/bench-perf.py --baseline /path/to/main/toolseal \
  --candidate target/release/toolseal --pairs 9 --out samples.json
```

The benchmark creates JSON-RPC catalogs with 64, 1,000, and 8,000 tools.
It alternates fresh CLI invocations with warm filesystem data. It checks
stdout and status for every pair. It also compares the emitted lockfile
byte for byte. Peak RSS includes the whole ToolSeal process and is obtained
from Linux `wait4`. A small native launcher keeps the Python fixture
generator's memory outside this measurement. The reported times are medians.

## Already-parsed catalog

Run `cargo build --release --locked --example measure-fingerprint` for the
generic API. To compare with the baseline, copy only
`examples/measure-fingerprint.rs` into a baseline checkout and run the same
command there. Save each compiled executable before rebuilding.

To run the candidate against the same fixture through the borrowed API:

```sh
cargo rustc --release --locked --example measure-fingerprint -- --cfg benchmark_borrowed
target/release/examples/measure-fingerprint 8000
```

The harness runs 15 measurements and reports the SHA-256 digest. It measures
peak additional live bytes requested from Rust's allocator during the call.
That includes the sorted references and the 16 KiB hash buffer. It excludes
the already-parsed catalog, allocator overhead, stack, and process memory.
It does not measure total memory or parse time. The generic API still
serializes arbitrary Rust types to values; callers with `&[Value]` can
select `fingerprint_values` to avoid making a second tree.

## Local results

Linux, Rust 1.96.0, optimized builds. The 8,000-tool input was 11.9 MiB.

| 8,000-tool CLI case | Median time (main → patch) | Median peak RSS (main → patch) |
| --- | ---: | ---: |
| inspect | 449.96 → 132.04 ms | 194.7 → 71.2 MiB |
| lock | 560.40 → 176.03 ms | 252.6 → 71.3 MiB |
| verify_equal | 1529.35 → 262.39 ms | 350.4 → 132.7 MiB |
| verify_drift | 1584.43 → 333.93 ms | 350.4 → 132.7 MiB |
| diff | 904.46 → 236.46 ms | 325.8 → 132.9 MiB |

The already-parsed 8,000-tool kernel produced the same digest. Median time
went from 61.54 to 25.52 ms (2.4×), and peak additional heap went from
35,256,384 to 208,384 bytes (169× less). That heap figure is not CLI RSS.
No measured workload achieved 100× lower end-to-end latency.

## Second pass: large-file verification

```sh
python3 scripts/bench-perf.py --baseline /path/to/main/toolseal \
  --first /path/to/first-patch/toolseal --candidate target/release/toolseal \
  --only verify_equal verify_drift --counts 64 1000 8000 --pairs 11 --out verification.json
```

Use an optimized build for every arm. Start the benchmark with
`TOOLSEAL_VERIFY_SERIAL` unset. The script rotates all three binaries and
checks exact CLI output and exit code for each well-formed input.
The final CLI integration test also checks malformed inputs and tampered
lockfiles, with the normal catalog-before-lock error order.

The normal verify path still validates the complete lock. It can reuse the
verified SHA-256 when the parsed tools would produce exactly the same v1
bytes. The fast path distinguishes signed floating-point zero even when
ordinary structural equality does not. A prepared lock borrows its source
immutably and amortizes validation over independent observed catalogs.

For a parsed-catalog microbenchmark, copy `examples/measure-verify.rs` into
each baseline checkout, then build it with
`cargo build --release --locked --example measure-verify` and run it with
argument `8000`. To measure the prepared-lock case on the final patch, use
`cargo rustc --release --locked --example measure-verify -- --cfg benchmark_prepared`.
The fixture has independent observed and baseline allocations. This
benchmark does not include process startup or JSON parsing.

### Three-way local comparison

Linux, Rust 1.96.0, 11 measured invocations per arm.
Each cell gives median wall time and median peak resident memory.

| Case | Main | First patch | Second patch |
| --- | ---: | ---: | ---: |
| 64 tools, verify_equal | 7.94 ms / 4.1 MiB | 2.69 ms / 2.2 MiB | 2.37 ms / 2.4 MiB |
| 64 tools, verify_drift | 8.32 ms / 4.1 MiB | 2.58 ms / 2.3 MiB | 2.45 ms / 2.4 MiB |
| 1,000 tools, verify_equal | 165.69 ms / 44.9 MiB | 29.79 ms / 17.7 MiB | 25.68 ms / 17.8 MiB |
| 1,000 tools, verify_drift | 167.12 ms / 44.8 MiB | 29.20 ms / 17.7 MiB | 29.91 ms / 17.8 MiB |
| 8,000 tools, verify_equal | 1568.08 ms / 350.4 MiB | 283.32 ms / 132.7 MiB | 160.32 ms / 134.8 MiB |
| 8,000 tools, verify_drift | 1592.13 ms / 350.3 MiB | 277.83 ms / 132.7 MiB | 186.72 ms / 133.9 MiB |

Large unchanged verification was 9.8× faster than main and 1.77× faster
than the first patch. Peak RSS was 61.5% lower than main and about 2 MiB
higher than the first patch. No measured CLI operation reached 100×.
The optional serial path is useful when several large verifications are
already running in parallel or memory is tight.
