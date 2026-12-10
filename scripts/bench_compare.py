#!/usr/bin/env python3
"""Compare CHILL LLVM benchmarks with C reference implementations."""

from __future__ import annotations

import argparse
import os
import statistics
import subprocess
import sys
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


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--benchmark", default=None)
    args = parser.parse_args()

    run_checked(["cargo", "build", "--release"], cwd=ROOT)
    z200c = ROOT / "target" / "release" / "z200c"

    directories = sorted(path.parent for path in BENCHMARKS.glob("*/Chill.toml"))
    if args.benchmark is not None:
        directories = [path for path in directories if path.name == args.benchmark]
    if not directories:
        raise SystemExit("no benchmarks found")

    print(f"{'benchmark':24} {'chill ms':>12} {'c ms':>12} {'ratio':>8}")
    for directory in directories:
        run_checked([str(z200c), "compile", "--backend=llvm", str(directory)])
        chill_binary = directory / "target" / "z200c" / f"{directory.name}-llvm"
        input_path = directory / "input.txt"
        input_text = input_path.read_text() if input_path.exists() else None
        chill_time, chill_output = measure([str(chill_binary)], args.runs, input_text=input_text)

        reference = directory / "reference.c"
        if reference.exists():
            c_binary = directory / "target" / "z200c" / "reference-c"
            c_binary.parent.mkdir(parents=True, exist_ok=True)
            run_checked(["cc", "-O2", "-std=c11", str(reference), "-o", str(c_binary)])
            c_time, c_output = measure([str(c_binary)], args.runs, input_text=input_text)
            if chill_output != c_output:
                raise SystemExit(f"{directory.name}: output mismatch")
            ratio = chill_time / c_time if c_time > 0 else float("inf")
            print(f"{directory.name:24} {chill_time * 1000:12.2f} {c_time * 1000:12.2f} {ratio:8.2f}")
        else:
            print(f"{directory.name:24} {chill_time * 1000:12.2f} {'n/a':>12} {'n/a':>8}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
