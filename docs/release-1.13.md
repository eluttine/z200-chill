# 1.13 development plan

Status: **complete**. Release checklist: [release-1.13.0.md](release-1.13.0.md).

Branch: `1.13-dev`

Release focus: **exception overhead and moreta debug layouts**.

## Completed

- `benchmarks/exception-handling` now compares against C `setjmp`/`longjmp`.
  - Local ratio is roughly 17x, exposing handler setup cost.
- Moreta debug layouts for module, region, and task modes with scalar or
  supported record components.
- Exception handlers use `_setjmp`; `exception-handling` improves from ~17x to
  ~1.2x C.

## Remaining

- Moreta layouts with unsupported component types.
- Further benchmark workload families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
