# 1.10 development plan

Status: **complete**. Release checklist: [release-1.10.0.md](release-1.10.0.md).

Branch: `1.10-dev`

Release focus: **LLVM call overhead**.

## Completed

- LLVM drops `z_cleanup_mark` / `z_cleanup_run` pairs from functions that:
  - register no `z_cleanup_push`, and
  - set up no `z_handler_init`.
- LLVM drops `z_handler_current` / `z_handler_set` save/restore from functions
  that install no handler.
- Added `llvm_strips_unused_bookkeeping` regression.
- Added `llvm_avoids_redundant_integer_checks` regression.
- `procedure-call` benchmark improved from ~6.6x to ~4.4x versus C in the local
  baseline.
- Tail-recursive procedures can now become loops; the stack-overflow test uses a
  non-tail recursion so it still exercises stack growth.
- Duplicate `z_check_int` calls on already-checked values are folded.

## Remaining

- DWARF records, text, powersets, and multidimensional arrays.
- Further benchmark workload families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
