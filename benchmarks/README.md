# Benchmark suite

Small CHILL benchmarks with equivalent C reference programs.

Current families:

| Benchmark | Focus |
| --- | --- |
| `arithmetic` | checked integer arithmetic and control flow |
| `array-sum` | input-driven one-dimensional arrays |
| `matrix-multiply` | multidimensional arrays and nested loops |
| `moreta-dispatch` | module-mode object method dispatch and state copy/commit |
| `text-format` | `WRITETEXT`/`READTEXT` formatting and parsing |
| `allocation` | `ALLOCATE`/`TERMINATE` string allocation |
| `concurrency-pipeline` | producer/consumer buffer throughput (CHILL-only) |
| `float-loop` | floating-point arithmetic and branching |

Each benchmark directory contains:

- `Chill.toml`
- `src/main.ch`
- `reference.c`
- optional `input.txt` fed to both programs on stdin
- `target/` after compilation

Run comparisons with:

```sh
scripts/bench_compare.py --runs 5
```

The harness:

1. builds the release compiler,
2. compiles the CHILL program with the LLVM backend,
3. compiles `reference.c` with `cc -O2`,
4. verifies identical output,
5. reports median wall-clock times and the CHILL/C ratio.

These are microbenchmarks, not a complete language-performance evaluation.
Runtime checks, reference counting, text, object dispatch, and concurrency should
be added as separate benchmark families over time.

When adding benchmarks, ensure the C reference cannot constant-fold or eliminate
the measured work. Prefer data or control flow that both implementations must
perform, and verify generated code when a ratio looks implausibly large.
