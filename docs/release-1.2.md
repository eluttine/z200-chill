# 1.2 development plan

Status: **complete for initial benchmark suite**. Release checklist: [release-1.2.0.md](release-1.2.0.md).

Branch: `1.2-dev`

Release focus: **benchmark suite and language-performance comparison**.

## Goals

1. CHILL vs C reference benchmarks.
2. Repeatable comparison harness.
3. Expand benchmark families over time.
4. LLVM debug/DWARF and packaging work if time permits.

## Completed

- Added `benchmarks/arithmetic` with:
  - CHILL LLVM implementation,
  - equivalent C reference,
  - checksum verification.
- Added `scripts/bench_compare.py`:
  - builds the release compiler,
  - compiles CHILL and C,
  - verifies output,
  - reports median times and CHILL/C ratio.

## Remaining

1. More benchmark families: numeric, text, allocation, objects, concurrency.
   Ensure reference implementations cannot constant-fold the measured work.
2. LLVM DWARF/debug metadata.
3. Package/installation story.
