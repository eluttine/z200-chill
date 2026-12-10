# 1.6 development plan

Status: **complete**. Release checklist: [release-1.6.0.md](release-1.6.0.md).

Branch: `1.6-dev`

Release focus: **LLVM debug information and developer tooling**.

This branch accumulates changes before the next release.

## Completed

- Opt-in DWARF line-table metadata (`Z200C_LLVM_DEBUG=1`).
  - per-function `DISubprogram`,
  - `DILocation` entries from emitted source locations,
  - lexical-block file scopes for secondary files,
  - `!dbg` attachments on generated instructions,
  - `clang -g` when enabled.
- `llvm_emits_debug_line_tables` regression using `readelf`.
- `docs/debug-info.md`.
- Added `benchmarks/float-loop`:
  - floating-point arithmetic and branching,
  - equivalent C reference,
  - input-driven iteration count.
- `CHILL/C` float-loop ratio is approximately 1.0 in the local baseline.

## Accumulating

- More debug metadata: variable/type info and CHILL procedure names.
- Further benchmark families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
