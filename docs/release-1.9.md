# 1.9 development plan

Branch: `1.9-dev`

Release focus: **diagnostics and benchmark tooling**.

This branch accumulates changes before the next release.

## Completed

- `benchmarks/procedure-call`:
  - recursive procedure calls,
  - checked integer arithmetic,
  - equivalent C reference.
- Benchmark harness `--format json` output with time, ratio, and RSS fields.
- Benchmark regression baselines:
  - `--save-baseline PATH` records JSON results,
  - `--baseline PATH` checks CHILL medians,
  - `--max-regression PCT` sets the budget (default 25%).
- LLVM deadlock diagnostics include blocked-process and receiver counts.
- Deadlock tests assert the detailed counts.
- Documentation updates for the message and JSON output.

## Accumulating

- More debug metadata: variable/type info.
- Further benchmark workload families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
