#!/usr/bin/env python3
"""Compare two optimized ToolSeal binaries on warm files and fresh Linux processes."""

import argparse
import json
from pathlib import Path
import random
import statistics
import tempfile
import subprocess


def run(child, command, dir, expected):
    out, err = dir / "stdout", dir / "stderr"
    proc = subprocess.run([str(child), str(out), str(err), *command], capture_output=True)
    assert proc.returncode == expected, (command, proc.stderr, err.read_text())
    elapsed, rss, cpu = proc.stdout.split()
    return out.read_bytes(), (float(elapsed), int(rss), float(cpu))


def generate(dir, count, width):
    randomizer = random.Random(count)
    order = list(range(count))
    randomizer.shuffle(order)
    text = ('About this declared tool: "quoted" and Unicode −. ' * width).strip()
    catalog = [
        {
            "name": f"tool_{i:06d}",
            "description": f"{i}: {text}",
            "inputSchema": {
                "type": "object",
                "properties": {
                    f"field_{k:02d}": {"type": "string", "description": text, "default": f"key{i}"}
                    for k in range(4)
                },
                "required": ["field_03", "field_00"],
                "additionalProperties": False,
            },
            "annotations": {"readOnlyHint": True, "openWorldHint": False},
        }
        for i in order
    ]
    here = dir / "catalog.json"
    envelope = {"jsonrpc": "2.0", "id": 1, "result": {"tools": catalog}}
    here.write_text(json.dumps(envelope, ensure_ascii=False, separators=(",", ":")))
    catalog[0]["description"] += " Drift."
    changed = dir / "changed.json"
    changed.write_text(json.dumps(envelope, ensure_ascii=False, separators=(",", ":")))
    return here, changed


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--baseline", required=True, type=Path)
    p.add_argument("--first", type=Path, help="optional first-patch binary")
    p.add_argument("--candidate", type=Path)
    p.add_argument("--pairs", type=int, default=9)
    p.add_argument("--only", nargs="+")
    p.add_argument("--counts", type=int, nargs="+", default=[64, 1000, 8000])
    p.add_argument("--out", required=True, type=Path)
    a = p.parse_args()
    if a.pairs < 1 or any(x < 1 for x in a.counts):
        p.error("use positive counts and pairs")
    binaries = {"baseline": str(a.baseline.resolve())}
    if a.first:
        binaries["first"] = str(a.first.resolve())
    if a.candidate:
        binaries["candidate"] = str(a.candidate.resolve())
    out = []
    with tempfile.TemporaryDirectory(prefix="toolseal-bench-") as temp:
        temp = Path(temp)
        child = temp / "measure"
        subprocess.run(["cc", "-O2", "-Wall", "-Wextra", "-Werror",
                        str(Path(__file__).with_name("bench-perf-child.c")),
                        "-o", str(child)], check=True)
        for count in a.counts:
            cat, change = generate(temp, count, 4)
            lock = temp / "baseline.lock"
            run(child, [binaries["baseline"], "lock", str(cat), "--output", str(lock)], temp, 0)
            result = temp / "result.lock"
            for case, input_file, tail, code in [
                ("inspect", cat, [], 0),
                ("lock", cat, ["--output", str(result)], 0),
                ("verify_equal", cat, ["--lock", str(lock)], 0),
                ("verify_drift", change, ["--lock", str(lock)], 2),
                ("diff", change, ["--lock", str(lock)], 2),
            ]:
                if a.only and case not in a.only:
                    continue
                arms = {key: [] for key in binaries}
                expected = None
                for pair in range(a.pairs + 1):
                    order = list(binaries)
                    offset = pair % len(order)
                    for key in order[offset:] + order[:offset]:
                        command = case.split("_")[0]
                        stdout, (ms, rss_kib, cpu_ms) = run(
                            child, [binaries[key], command, str(input_file)] + tail, temp, code)
                        if expected is None:
                            expected = stdout
                        assert expected == stdout, (case, key)
                        if case == "lock":
                            assert result.read_bytes() == lock.read_bytes(), key
                        if pair:
                            arms[key].append(dict(ms=ms, rss_kib=rss_kib, cpu_ms=cpu_ms))
                row = dict(case=case, tools=count, input_bytes=cat.stat().st_size,
                           lock_bytes=lock.stat().st_size, samples=arms)
                out.append(row)
                print(count, case, {k: {f: round(statistics.median(s[f] for s in samples), 3)
                       for f in samples[0]} for k, samples in arms.items()}, flush=True)
    a.out.write_text(json.dumps(out, indent=2) + "\n")

if __name__ == "__main__":
    main()
