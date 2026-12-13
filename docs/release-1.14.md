# 1.14 development plan

Branch: `1.14-dev`

Release focus: **test harness consolidation**.

This branch accumulates changes before the next release.

## Completed

- Replaced 83 repeated LLVM-availability checks in `tests/cli.rs` with a
  `skip_without_llvm!` macro.
- Added `scripts/check_fixtures.sh` consolidating normal, debug, fail, external,
  and pipeline verification modes.
- `benchmarks/array-search` for branch-heavy binary search.

## Accumulating

- Further test-harness consolidation.
- Moreta layouts with unsupported component types.
- Further benchmark workload families.
- Post-1.0 semantic extensions.
