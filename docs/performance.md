# Performance baseline

Status: **reference baseline for 1.x releases**.

These numbers are not pass/fail thresholds. They are a reproducible reference for
spotting large regressions in compiler startup, LLVM code generation, and runtime
startup on the development machine.

## Environment

Recorded 2026-12-08:

```text
arch:    x86_64
cpus:    8
rustc:   1.100.0
clang:   23.1.3
build:   cargo build --release
opt:     default LLVM -O2
```

## Benchmark scripts

Build/run timings:

```sh
scripts/bench.sh
```

CHILL vs C reference benchmarks:

```sh
scripts/bench_compare.py --runs 5
```

The compare harness compiles each `benchmarks/*` program with the LLVM backend,
compiles the equivalent C reference, verifies identical output, and reports median
wall-clock times, the CHILL/C ratio, and peak resident set size for both programs.
Pass `--format json` for machine-readable results.

Local regression baselines can be recorded and checked:

```sh
scripts/bench_compare.py --runs 5 --save-baseline /tmp/z200c-bench.json
scripts/bench_compare.py --runs 5 --baseline /tmp/z200c-bench.json --max-regression 25
```

The check compares CHILL medians, ignores new or missing benchmarks with a note,
and exits non-zero when the budget is exceeded. Baselines are local reference
points, not portable thresholds.

LLVM builds use link-time optimization by default so runtime helpers such as
checked arithmetic and bounds checks can inline. Functions that register no
cleanups also skip cleanup marks and runs, and functions that install no handler
skip handler save/restore, removing bookkeeping from scalar-only procedures. Set `Z200C_LLVM_LTO=0` to compare
non-LTO builds.

Peak RSS is sampled from `/proc/<pid>/status` (`VmHWM`) after the benchmark has
`exec`ed. It is a high-water mark, not an allocation total, and it excludes the
harness process. Small C references can report below 1 MiB because static binaries
touch few pages; CHILL programs carry the package runtime, so some fixed overhead
is expected.

The script builds the release compiler and reports compile/run timings for
`examples/pipeline` at `-O0` and `-O2`. If `../chill-test/corrected` exists, it also
measures the external finite concurrency example.

## Workloads

### `examples/pipeline`

```sh
target/release/z200c compile --backend=llvm examples/pipeline
Z200C_VIRTUAL_TIME=1 ./examples/pipeline/target/z200c/pipeline-llvm
```

Reference:

| Step | Time |
| --- | ---: |
| LLVM compile + clang link | ~2.7 s |
| run | ~0.005 s |

### External finite concurrency example

```sh
target/release/z200c compile --llvm corrected/all-examples-both-finite.ch
Z200C_VIRTUAL_TIME=1 Z200C_MAX_PROCESS_STEPS=200000 \
  corrected/target/z200c/all-examples-both-finite-llvm
```

Reference:

| Step | Time |
| --- | ---: |
| LLVM compile + clang link | ~2.7 s |
| bounded virtual-time run | ~0.002 s |

## Interpretation

- Compile time is dominated by clang linking, not frontend analysis.
- Runtime startup and bounded cooperative scheduling are fast in these examples.
- Virtual time avoids real timer sleeping; real-time runs will take longer.
- Machine load and filesystem cache affect these numbers.

## Regression policy

For now:

- keep the optimizer smoke test for `-O0` and `-O2`;
- re-run these commands for release candidates;
- investigate regressions larger than roughly 2x;
- do not add hard timing assertions to CI until a stable benchmark harness exists.

The `benchmarks/*` suite now provides repeated runs and statistical summaries in
addition to these compile/run timings.

Release verification uses `scripts/check_fixtures.sh` to run the LLVM fixtures in
normal and debug modes, check failure diagnostics, and exercise the external
examples and pipeline.
