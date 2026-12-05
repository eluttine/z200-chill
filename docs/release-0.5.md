# 0.5 development plan

Status: **complete**. Release checklist: [release-0.5.0.md](release-0.5.0.md).

Branch: `0.5-dev`

Release focus: **structural refactoring and semantic hardening**. No new
user-facing language features are required for this cycle.

## Constraints

- Keep behavior unchanged during refactors.
- C backend remains the default and does not grow moreta/concurrency.
- Interpreter remains the semantic reference.
- LLVM remains opt-in via `z200c compile --llvm`.
- Every refactor commit keeps the full test and fixture gates green.

## Completed refactors

- Reusable `Package` test harness in `tests/cli.rs`; newer LLVM tests migrated.
- LLVM runtime declarations centralized in one constant.
- `Local`/`Global` constructors replace ad-hoc construction.
- LLVM ownership classification unified in `declarations.rs`.
- `runtime/z200rt.c` grouped into explicit sections.
- Shared `StmtVisitor` / `walk_stmts` in `src/ir.rs` for statement traversals.
- LLVM backend split:
  - `src/llvm_backend/types.rs`
  - `src/llvm_backend/declarations.rs`
  - `src/llvm_backend/expr.rs`
  - `src/llvm_backend/stmt.rs`
  - `src/llvm_backend/moreta.rs`
- Interpreter split:
  - `src/interp/expr.rs` (`eval_ir`)
  - `src/interp/stmt.rs` (`exec_stmts`)

## Remaining refactors

1. Migrate more simple `tests/cli.rs` tests to `Package`.
2. Migrate remaining simple CLI tests incrementally as helpers fit.
3. Reduce remaining duplicated backend mapping code outside ownership.

## Semantic hardening

Completed:

- Path-sensitive `OUT` definite assignment: every control-flow branch must assign
  the parameter, or the call raises `OUT parameter `x` was not assigned`.
- Interpreter main-process `STOP` parity with the LLVM backend.
- Interpreter region-call timeout supervision: region/object waiters participate
  in timed-waiter expiry and run enclosing `TIMEOUT` actions.

Candidates:

1. Bit strings longer than 512 bits.
2. Full `Undefined` tracking for locals, partial structures, and paths.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus:

- all `tests/run_ok` fixtures under `--llvm`
- all `tests/run_fail` expected diagnostics under `--llvm`
- external `corrected/all-examples*.ch` compile
- finite/bounded external runs
- `examples/pipeline`

## Release

Follow `docs/release-0.4.0.md` as the checklist template once the refactor and at
least one hardening item are complete.
