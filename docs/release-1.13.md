# 1.13 development plan

Branch: `1.13-dev`

Release focus: **exception overhead and diagnostics**.

This branch accumulates changes before the next release.

## Completed

- `benchmarks/exception-handling` now compares against C `setjmp`/`longjmp`.
  - Local ratio is roughly 17x, exposing handler setup cost.
- Moreta debug layouts for module, region, and task modes with scalar or
  supported record components.

## Accumulating

- Moreta debug layouts.
- Further benchmark workload families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
