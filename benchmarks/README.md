# Benchmark suite

Small CHILL benchmarks with equivalent C reference programs.

Current families:

| Benchmark | Focus |
| --- | --- |
| `arithmetic` | checked integer arithmetic and control flow |
| `array-sum` | input-driven one-dimensional arrays |
| `array-search` | branch-heavy binary search over arrays |
| `matrix-multiply` | multidimensional arrays and nested loops |
| `matrix-transpose` | strided multidimensional access and copies |
| `moreta-dispatch` | module-mode object method dispatch and state copy/commit |
| `text-format` | `WRITETEXT`/`READTEXT` formatting and parsing |
| `allocation` | `ALLOCATE`/`TERMINATE` string allocation |
| `concurrency-pipeline` | producer/consumer buffer throughput (CHILL-only) |
| `float-loop` | floating-point arithmetic and branching |
| `procedure-call` | recursive procedure calls and checked arithmetic |
| `record-update` | structure arrays, field access, and aggregate checksums |
| `array-copy` | array-to-array copies and later reads |
| `exception-handling` | raise/catch overhead versus C `setjmp`/`longjmp` |

Each benchmark directory contains:

- `Chill.toml`
- `src/main.ch`
- `reference.c`
- optional `input.txt` fed to both programs on stdin
- `target/` after compilation

Run comparisons with:

```sh
scripts/bench_compare.py --runs 5
scripts/bench_compare.py --format json --runs 5
```

`--format json` emits one object per benchmark with `benchmark`, `chill_ms`,
`c_ms`, `ratio`, `chill_rss_kb`, and `c_rss_kb`. Missing C references and
unavailable samples are `null`.

## Performance baselines

Save a local baseline and check later runs against it:

```sh
scripts/bench_compare.py --runs 5 --save-baseline /tmp/z200c-baseline.json
scripts/bench_compare.py --runs 5 --baseline /tmp/z200c-baseline.json
scripts/bench_compare.py --runs 5 --baseline /tmp/z200c-baseline.json --max-regression 25
```

`--max-regression` defaults to 25%. The check exits non-zero when any shared
benchmark's CHILL median exceeds the budget, and reports new or missing
benchmarks without failing. Baselines are machine- and load-dependent; record
them on the same host with the same `--runs` value.

The harness:

1. builds the release compiler,
2. compiles the CHILL program with the LLVM backend,
3. compiles `reference.c` with `cc -O2`,
4. verifies identical output,
5. reports median wall-clock times, the CHILL/C ratio, and peak RSS for both
   programs.

Peak RSS is sampled from `/proc/<pid>/status` (`VmHWM`) after `exec`, because
`wait4` would include the harness's own Python image in the child's high-water
mark. Sampling only works on Linux, which matches the project target.

These are microbenchmarks, not a complete language-performance evaluation.
Runtime checks, reference counting, text, object dispatch, and concurrency should
be added as separate benchmark families over time.

When adding benchmarks, ensure the C reference cannot constant-fold or eliminate
the measured work. Prefer data or control flow that both implementations must
perform, and verify generated code when a ratio looks implausibly large.

Peak-RSS numbers catch a common failure: if the C reference allocates an array but
its RSS stays near zero, the optimizer probably removed the array and the timing
comparison is meaningless. `array-sum` forces the stores to stay observable by
reading the array through a `volatile` view before checking the result.
