# 0.5 development plan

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
- Shared `StmtVisitor` / `walk_stmts` in `src/ir.rs` for statement traversals.
- LLVM backend split:
  - `src/llvm_backend/types.rs`
  - `src/llvm_backend/declarations.rs`
  - `src/llvm_backend/expr.rs`
  - `src/llvm_backend/stmt.rs`
- Interpreter split:
  - `src/interp/expr.rs` (`eval_ir`)
  - `src/interp/stmt.rs` (`exec_stmts`)

## Remaining refactors

1. Migrate more simple `tests/cli.rs` tests to `Package`.
2. Extract LLVM moreta/task codegen helpers into `src/llvm_backend/moreta.rs`.
3. Organize `runtime/z200rt.c` into clearer sections and shared message helpers.
4. Reduce remaining duplicated backend type/ownership mapping.

## Semantic hardening candidates

1. Bit strings longer than 512 bits.
2. Full `Undefined` tracking for locals, partial structures, and paths.
3. Path-sensitive `OUT` definite-assignment checking.
4. Interpreter parity for LLVM-only region timeouts and main-process `STOP`.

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
