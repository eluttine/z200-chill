# 1.4 development plan

Branch: `1.4-dev`

Release focus: **multidimensional-array benchmark coverage**.

## Goals

1. Add a larger array/loop benchmark.
2. Keep CHILL and C outputs verified.
3. Avoid constant-foldable reference implementations.

## Completed

- Added `benchmarks/matrix-multiply` with stdin-controlled size.
- Extended benchmark suite to three families.

## Remaining

1. More benchmark families.
2. LLVM DWARF/debug metadata.
3. Package/installation story.
