#!/usr/bin/env python3
"""Compare CHILL LLVM benchmarks with C reference implementations."""

from __future__ import annotations

import argparse
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCHMARKS = ROOT / "benchmarks"


def run_checked(command: list[str], cwd: Path | None = None) -> None:
    result = subprocess.run(
        command,
        cwd=cwd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    if result.returncode != 0:
        print(result.stdout, end="")
        print(result.stderr, end="", file=sys.stderr)
        raise SystemExit(f"command failed: {' '.join(command)}")


def measure(
    command: list[str],
    runs: int,
    cwd: Path | None = None,
    input_text: str | None = None,
) -> tuple[float, str]:
    samples: list[float] = []
    output = ""
    for _ in range(runs):
        start = time.perf_counter_ns()
        result = subprocess.run(
            command,
            cwd=cwd,
            input=input_text,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        end = time.perf_counter_ns()
        if result.returncode != 0:
            print(result.stderr, end="", file=sys.stderr)
            raise SystemExit(f"benchmark failed: {' '.join(command)}")
        output = result.stdout
        samples.append((end - start) / 1_000_000_000)
    return statistics.median(samples), output


def format_rss(kib: int) -> str:
    return f"{kib / 1024:.1f}" if kib else "n/a"


def read_vm_hwm(pid: int) -> int:
    """Return the process high-water RSS in KiB, or 0 if unavailable."""
    try:
        with open(f"/proc/{pid}/status", encoding="utf-8") as status:
            for line in status:
                if line.startswith("VmHWM:"):
                    return int(line.split()[1])
    except OSError:
        return 0
    return 0


def measure_peak_rss(
    command: list[str],
    runs: int,
    cwd: Path | None = None,
    input_text: str | None = None,
) -> int:
    """Return peak RSS in KiB, sampled from `/proc/<pid>/status`.

    ``wait4`` cannot be used here: a forked child inherits the parent Python
    image's high-water mark, which is much larger than the benchmark. Sampling
    ``VmHWM`` after `exec` avoids that contamination.
    """
    target = os.path.realpath(command[0])
    peak = 0
    for _ in range(max(1, runs)):
        peak = max(peak, run_peak_rss(command, cwd, input_text, target))
    return peak


def run_peak_rss(
    command: list[str],
    cwd: Path | None,
    input_text: str | None,
    target: str,
) -> int:
    stdin: object = subprocess.DEVNULL
    input_file = None
    if input_text is not None:
        input_file = tempfile.TemporaryFile()
        input_file.write(input_text.encode())
        input_file.seek(0)
        stdin = input_file
    with tempfile.TemporaryFile() as discard:
        process = subprocess.Popen(
            command,
            cwd=cwd,
            stdin=stdin,
            stdout=discard,
            stderr=discard,
        )
        peak = 0
        try:
            # Wait for exec so the parent image's high-water mark is not counted.
            while process.poll() is None:
                try:
                    if os.readlink(f"/proc/{process.pid}/exe") == target:
                        break
                except OSError:
                    break
            while process.poll() is None:
                peak = max(peak, read_vm_hwm(process.pid))
            peak = max(peak, read_vm_hwm(process.pid))
            code = process.wait()
        finally:
            if input_file is not None:
                input_file.close()
    if code != 0:
        raise SystemExit(f"benchmark failed: {' '.join(command)}")
    return peak


def compare_baseline(
    rows: list[dict[str, object]],
    path: Path,
    max_regression: float,
) -> int:
    """Compare CHILL timings with a saved JSON baseline.

    Returns 1 when any benchmark is slower than the allowed percentage.
    Missing benchmarks in either file are reported but do not fail the run.
    """
    try:
        baseline_rows = json.loads(path.read_text())
    except FileNotFoundError:
        raise SystemExit(f"baseline not found: {path}") from None
    except json.JSONDecodeError as error:
        raise SystemExit(f"invalid baseline {path}: {error}") from None
    if not isinstance(baseline_rows, list):
        raise SystemExit(f"invalid baseline {path}: expected a list")

    baseline = {
        str(row.get("benchmark")): row
        for row in baseline_rows
        if isinstance(row, dict)
    }
    regressions = 0
    seen = set()
    for row in rows:
        name = str(row["benchmark"])
        seen.add(name)
        previous = baseline.get(name)
        if previous is None:
            print(f"baseline: {name} is new", file=sys.stderr)
            continue
        before = previous.get("chill_ms")
        after = row.get("chill_ms")
        if not isinstance(before, (int, float)) or not isinstance(after, (int, float)):
            continue
        limit = float(before) * (1.0 + max_regression / 100.0)
        if float(after) > limit:
            change = (float(after) / float(before) - 1.0) * 100.0
            print(
                f"regression: {name} {change:+.1f}% "
                f"({before:.2f} -> {after:.2f} ms, "
                f"limit {max_regression:.0f}%)",
                file=sys.stderr,
            )
            regressions += 1
    for name in sorted(set(baseline) - seen):
        print(f"baseline: {name} is missing from this run", file=sys.stderr)
    if regressions:
        print(
            f"{regressions} benchmark(s) exceeded the "
            f"{max_regression:.0f}% regression budget",
            file=sys.stderr,
        )
        return 1
    print("baseline: no regressions", file=sys.stderr)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--benchmark", default=None)
    parser.add_argument(
        "--format",
        choices=("table", "json"),
        default="table",
        help="output format (default: table)",
    )
    parser.add_argument(
        "--save-baseline",
        metavar="PATH",
        default=None,
        help="write results as a JSON baseline for later --baseline checks",
    )
    parser.add_argument(
        "--baseline",
        metavar="PATH",
        default=None,
        help="compare results against a previously saved baseline",
    )
    parser.add_argument(
        "--max-regression",
        type=float,
        default=25.0,
        metavar="PCT",
        help="allowed slow-down percentage when --baseline is used (default: 25)",
    )
    args = parser.parse_args()

    run_checked(["cargo", "build", "--release"], cwd=ROOT)
    z200c = ROOT / "target" / "release" / "z200c"

    directories = sorted(path.parent for path in BENCHMARKS.glob("*/Chill.toml"))
    if args.benchmark is not None:
        directories = [path for path in directories if path.name == args.benchmark]
    if not directories:
        raise SystemExit("no benchmarks found")

    rows: list[dict[str, object]] = []
    for directory in directories:
        run_checked([str(z200c), "compile", "--backend=llvm", str(directory)])
        chill_binary = directory / "target" / "z200c" / f"{directory.name}-llvm"
        input_path = directory / "input.txt"
        input_text = input_path.read_text() if input_path.exists() else None
        chill_time, chill_output = measure(
            [str(chill_binary)], args.runs, input_text=input_text
        )
        chill_rss = measure_peak_rss(
            [str(chill_binary)], args.runs, input_text=input_text
        )

        reference = directory / "reference.c"
        if reference.exists():
            c_binary = directory / "target" / "z200c" / "reference-c"
            c_binary.parent.mkdir(parents=True, exist_ok=True)
            run_checked(["cc", "-O2", "-std=c11", str(reference), "-o", str(c_binary)])
            c_time, c_output = measure([str(c_binary)], args.runs, input_text=input_text)
            c_rss = measure_peak_rss(
                [str(c_binary)], args.runs, input_text=input_text
            )
            if chill_output != c_output:
                raise SystemExit(f"{directory.name}: output mismatch")
            ratio = chill_time / c_time if c_time > 0 else None
            rows.append(
                {
                    "benchmark": directory.name,
                    "chill_ms": round(chill_time * 1000, 2),
                    "c_ms": round(c_time * 1000, 2),
                    "ratio": round(ratio, 2) if ratio is not None else None,
                    "chill_rss_kb": chill_rss or None,
                    "c_rss_kb": c_rss or None,
                }
            )
        else:
            rows.append(
                {
                    "benchmark": directory.name,
                    "chill_ms": round(chill_time * 1000, 2),
                    "c_ms": None,
                    "ratio": None,
                    "chill_rss_kb": chill_rss or None,
                    "c_rss_kb": None,
                }
            )

    if args.save_baseline is not None:
        Path(args.save_baseline).write_text(json.dumps(rows, indent=2) + "\n")

    regression_code = 0
    if args.baseline is not None:
        regression_code = compare_baseline(
            rows,
            Path(args.baseline),
            args.max_regression,
        )

    if args.format == "json":
        json.dump(rows, sys.stdout, indent=2)
        sys.stdout.write("\n")
    else:
        print(
            f"{'benchmark':24} {'chill ms':>10} {'c ms':>10} {'ratio':>8} "
            f"{'chill MiB':>10} {'c MiB':>8}"
        )
        for row in rows:
            c_ms = (
                f"{row['c_ms']:10.2f}" if row["c_ms"] is not None else f"{'n/a':>10}"
            )
            ratio = (
                f"{row['ratio']:8.2f}" if row["ratio"] is not None else f"{'n/a':>8}"
            )
            c_rss = (
                format_rss(row["c_rss_kb"]) if row["c_rss_kb"] is not None else "n/a"
            )
            print(
                f"{str(row['benchmark']):24} {row['chill_ms']:10.2f} {c_ms} "
                f"{ratio} {format_rss(row['chill_rss_kb']):>10} {c_rss:>8}"
            )

    return regression_code


if __name__ == "__main__":
    raise SystemExit(main())
