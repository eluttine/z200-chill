# 1.5 development plan

Status: **complete**. Release checklist: [release-1.5.0.md](release-1.5.0.md).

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
- Added `benchmarks/allocation`:
  - CHILL `ALLOCATE(CHARS(...))` / `TERMINATE` per iteration,
  - equivalent C `malloc`/`free` reference.
- Benchmark suite now covers arithmetic, arrays, matrices, text formatting,
  moreta method dispatch, allocation, and concurrency throughput.
- LLVM now hoists constant-size `alloca` instructions into function entry blocks.
  This fixes stack growth in loops (`RECEIVE CASE`, block-local declarations) and
  substantially improves loop-heavy benchmarks.
- Added `llvm_hoists_loop_allocas` regression with a 16 KiB process stack.
- Enabled LLVM link-time optimization by default:
  - runtime and generated code are linked with `-flto`,
  - `Z200C_LLVM_LTO=0` disables it,
  - checked arithmetic, bounds checks, and runtime helpers now inline.
- Added `llvm_lto_can_be_disabled` regression.
- LTO and alloca hoisting substantially improved benchmark ratios.

- Added `docs/install.md` covering requirements, local install, runtime packaging,
  toolchain environment variables, and packaging notes.

## Accumulating

- More benchmark families if useful:
  - concurrency/pipeline throughput,
  - floating point/numeric.
- LLVM DWARF/debug metadata.
- Further test-harness consolidation.

## Release policy

Do not release after every commit. Collect a coherent set of changes, run the full
gate, then cut one release.
