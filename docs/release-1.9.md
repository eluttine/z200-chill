# 1.9 development plan

Status: **complete**. Release checklist: [release-1.9.0.md](release-1.9.0.md).

Branch: `1.9-dev`

Release focus: **diagnostics, benchmark tooling, and DWARF variables**.

## Completed

- `benchmarks/record-update`:
  - arrays of structure modes,
  - field stores and aggregate checksum,
  - equivalent C reference.
- `benchmarks/procedure-call`:
  - recursive procedure calls,
  - checked integer arithmetic,
  - equivalent C reference.
- Benchmark harness `--format json` output with time, ratio, and RSS fields.
- Benchmark regression baselines:
  - `--save-baseline PATH` records JSON results,
  - `--baseline PATH` checks CHILL medians,
  - `--max-regression PCT` sets the budget (default 25%).
- LLVM deadlock diagnostics include blocked-process and receiver counts.
- Opt-in `Z200C_STEP_REPORT=1` reports scheduler state when the step bound stops
  a run, in both the interpreter and LLVM runtime.
- DWARF local-variable metadata for scalar declarations:
  - basic types for `SHORT_INT`/`INT`/`LONG_INT`, `FLOAT`, and `BOOL`,
  - `DILocalVariable` plus `llvm.dbg.declare`,
  - source line per declaration,
  - module-level globals via `DIGlobalVariableExpression`,
  - scalar procedure, process, and moreta parameters,
  - single-dimension scalar array types,
  - full debug-info emission,
  - debug builds disable LTO because clang's LTO path crashes on some generated
    metadata.
- Deadlock tests assert the detailed counts.
- Documentation updates for diagnostics and tooling.

## Remaining

- DWARF records, text, powersets, and multidimensional arrays.
- Further benchmark workload families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
