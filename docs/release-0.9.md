# 0.9 development plan

Status: **complete**. Release checklist: [release-0.9.0.md](release-0.9.0.md).

Branch: `0.9-dev`

Release focus: **observability and developer experience**.

## Goals

1. Source locations on LLVM runtime failures.
2. Better process/runtime diagnostics.
3. Performance and optimizer smoke coverage.
4. Moreta visibility/interface work if time permits.
5. Association/file model work if time permits.

## Completed

- LLVM statements emit `z_set_location(file, line, column)` before execution.
- Runtime `z_fail` and unhandled-exception output include
  `file:line:column` when a location is set.
- Added source-location regression coverage.
- Added `Z200C_LLVM_OPT=-O0` / `-O2` optimizer smoke coverage.

## Deferred

1. Process/stack-overflow diagnostics.
2. Moreta visibility/interface completeness.
3. Association/file model completeness.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, external finite/bounded examples, and
`examples/pipeline`.
