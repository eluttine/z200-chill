# 1.8 development plan

Status: **complete**. Release checklist: [release-1.8.0.md](release-1.8.0.md).

Branch: `1.8-dev`

Release focus: **benchmark observability**.

This branch accumulates changes before the next release.

## Completed

- Benchmark harness reports peak resident set size for CHILL and C runs.
  - sampled from `/proc/<pid>/status` (`VmHWM`) after `exec`,
  - avoids the parent Python image inflating `wait4` results,
  - reports MiB alongside wall-clock time and ratio.
- `benchmarks/README.md` and `docs/performance.md` document the measurement.
- `array-sum` reference now reads its array through a `volatile` view; the old
  reference let the optimizer elide the array, which the new RSS column exposed.

## Accumulating

- More debug metadata: variable/type info.
- Further benchmark workload families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
