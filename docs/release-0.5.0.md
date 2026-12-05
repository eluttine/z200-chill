# 0.5.0 release checklist

Release focus: **structural refactoring and semantic hardening**. The C backend
remains the default native backend; the interpreter remains the semantic
reference.

## Scope

- [x] LLVM backend split into `types`, `declarations`, `expr`, `stmt`, `moreta`.
- [x] Interpreter split into `interp/expr` and `interp/stmt`.
- [x] Shared IR statement visitor.
- [x] Centralized LLVM runtime declarations.
- [x] `Local`/`Global` constructors.
- [x] Unified LLVM ownership classification.
- [x] Runtime source sections.
- [x] Reusable CLI test package harness.
- [x] Path-sensitive `OUT` definite assignment.
- [x] Interpreter/LLVM main-process `STOP` parity.
- [x] Interpreter/LLVM region-call timeout parity.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] All `tests/run_ok` fixtures compile and run under `--llvm`
- [x] All `tests/run_fail` diagnostics match under `--llvm`
- [x] External `corrected/all-examples*.ch` LLVM compile
- [x] External finite/bounded LLVM runs
- [x] `examples/pipeline` LLVM run

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.5.0`.
- [x] `CHANGELOG.md` 0.5.0 entry.
- [x] `docs/release-0.5.md` and refactoring notes updated.

## Known limitations

- C backend remains sequential and default.
- LLVM bit strings are limited to 512 bits.
- Undefined tracking and unassigned `OUT` checking remain conservative in edge
  cases.
- The LLVM runtime ABI is internal to this compiler/runtime pair.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.5-dev -m "Merge LLVM refactoring and hardening for 0.5.0"
git tag -a v0.5.0 -m "v0.5.0: LLVM refactoring and hardening"
git push origin main
git push origin v0.5.0
```
