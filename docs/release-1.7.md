# 1.7 development plan

Status: **complete**. Release checklist: [release-1.7.0.md](release-1.7.0.md).

Branch: `1.7-dev`

Release focus: **debuggability and developer tooling**.

This branch accumulates changes before the next release.

## Completed

- DWARF subprograms now derive names from generated symbols:
  - `module_0`,
  - process names,
  - moreta and task method symbols,
  - procedure symbols.
- DWARF subprogram linkage names preserve the LLVM symbol.
- Debug test now verifies subprogram names with `readelf --debug-dump=info`.
- CI runs `scripts/bench_compare.py --runs 1` as a benchmark-harness smoke test.

## Accumulating

- More debug metadata: variable/type info.
- Further benchmark families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
