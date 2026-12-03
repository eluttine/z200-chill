# 0.4.0 release checklist

Release focus: **LLVM concurrency hardening and semantic-gap closure**. The C
backend remains the default native backend; the interpreter remains the semantic
reference.

## Scope

- [x] Persistent task workers with FIFO job queues and serialized direct access.
- [x] `TERMINATE`/scope-exit worker shutdown and queued-job cancellation.
- [x] Region/task lock-wait timeout supervision.
- [x] Main-process `STOP` program termination.
- [x] Wide text (`WTEXT`) with UTF-8 code-point-aware text operations.
- [x] Bit strings up to 512 bits.
- [x] Arrays of references and module-mode objects.
- [x] Integer exponentiation.
- [x] Nested body modules and process `LOC` parameters.
- [x] Bounded string/bit/text length checks.
- [x] Interpreter-matching runtime diagnostics for supported `run_fail` cases.
- [x] Scheduler alignment and blocked-waiter deadlock reporting.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.4.0`.
- [x] `CHANGELOG.md` 0.4.0 entry.
- [x] `docs/llvm.md`, `docs/llvm-text.md`, `docs/llvm-concurrency.md`,
      `docs/llvm-task-workers.md`.
- [x] `README.md` remains accurate for the LLVM preview.

## Known limitations

- C backend remains sequential and default; it does not grow moreta/concurrency.
- LLVM bit strings are limited to 512 bits.
- Undefined tracking and unassigned `OUT` checking are conservative.
- Interpreter region-call timeout supervision and main-process termination remain
  deferred; the LLVM backend implements both.
- The LLVM runtime ABI is internal to this compiler/runtime pair.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.4-dev -m "Merge LLVM concurrency hardening for 0.4.0"
git tag -a v0.4.0 -m "v0.4.0: LLVM concurrency hardening"
git push origin main
git push origin v0.4.0
```
