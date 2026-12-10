# 1.1 development plan

Status: **complete for benchmark automation**. Release checklist: [release-1.1.0.md](release-1.1.0.md).

Branch: `1.1-dev`

Release focus: **post-1.0 developer experience and automation**.

## Goals

1. Repeatable benchmark automation.
2. LLVM debug/DWARF source metadata.
3. Package/installation documentation.
4. Continued test-harness consolidation.

## Completed

- Added `scripts/bench.sh`:
  - release build,
  - `examples/pipeline` compile/run at `-O0` and `-O2`,
  - optional external finite concurrency benchmark.
- Linked the benchmark script from `docs/performance.md`.

## Remaining

1. LLVM debug/DWARF source metadata.
2. Package/installation story.
3. Further test-harness consolidation.
