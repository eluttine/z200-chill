# 1.3 development plan

Branch: `1.3-dev`

Release focus: **input-driven benchmark coverage**.

## Goals

1. Add a benchmark whose C reference cannot constant-fold the loop.
2. Extend the harness to feed stdin to both programs.
3. Keep benchmark outputs verified.

## Completed

- Added `benchmarks/array-sum` with `input.txt`.
- Harness supports per-benchmark stdin input.
- Array-sum CHILL/C comparison works with checksum verification.

## Remaining

1. More benchmark families.
2. LLVM DWARF/debug metadata.
3. Package/installation story.
