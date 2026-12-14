# 1.14 development plan

Status: **complete**. Release checklist: [release-1.14.0.md](release-1.14.0.md).

Branch: `1.14-dev`

Release focus: **Z.200 conformance foundation**.

## Completed

- Replaced 83 repeated LLVM-availability checks in `tests/cli.rs` with a
  `skip_without_llvm!` macro.
- Added `scripts/check_fixtures.sh` consolidating normal, debug, fail, external,
  and pipeline verification modes.
- `benchmarks/array-search` for branch-heavy binary search.
- Z.200 clause conformance matrix tracking all 13 sections and appendices.
- Compiler directive clauses are accepted as trivia.
- Predefined value routines `ABS`, `PRED`, `SUCC`, `NUM`, `CARD`, `MAX`, `MIN`,
  `LENGTH` for strings, text, events, and buffers, layout-based `SIZE`,
  `UPPER`/`LOWER` for integer, float, char, string, array, and indexed text
  modes, and standard math routines.

## Remaining

- Mode-name arguments in predefined routines.
- Text/IO and association/access libraries.
- `GOTO` action.
- Moreta visibility and scheduler guarantees.
- Further test-harness consolidation and benchmark families.
