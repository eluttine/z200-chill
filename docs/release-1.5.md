# 1.5 development plan

Branch: `1.5-dev`

Release focus: **broader benchmark coverage and post-1.0 polish**.

This branch accumulates changes before the next release.

## Completed

- Added `benchmarks/text-format`:
  - CHILL `WRITETEXT`/`READTEXT` formatting and parsing,
  - equivalent C `snprintf`/`sscanf` reference.
- Added `benchmarks/moreta-dispatch`:
  - module-mode object method dispatch with state copy/commit,
  - equivalent C structure/function reference.
- Benchmark suite now covers arithmetic, arrays, matrices, text formatting, and
  moreta method dispatch.

## Accumulating

- More benchmark families if useful:
  - string allocation/reference counting,
  - concurrency/pipeline throughput,
  - floating point/numeric.
- LLVM DWARF/debug metadata.
- Package/installation documentation.
- Further test-harness consolidation.

## Release policy

Do not release after every commit. Collect a coherent set of changes, run the full
gate, then cut one release.
