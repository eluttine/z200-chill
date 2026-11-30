# 0.3.0 release checklist

Release focus: **LLVM concurrency preview**. The C backend remains the default
native backend; the interpreter remains the semantic reference.

## Scope

- [x] LLVM exceptions and handlers.
- [x] LLVM narrow text locations, formatting, and associations.
- [x] LLVM powersets.
- [x] LLVM associations/access and record I/O.
- [x] LLVM module linking for seized variables, procedures, and modes.
- [x] LLVM module-mode objects and base calls.
- [x] LLVM process scheduler, events, timers, signals, buffers, instances.
- [x] LLVM region locks and task-object calls.
- [x] Deterministic virtual time and bounded step limits.
- [x] Interpreter process-scope and cooperative-loop fixes.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] External `corrected/all-examples*.ch` LLVM compile
- [x] External finite/bounded LLVM runs
- [x] `examples/pipeline` LLVM run

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.3.0`.
- [x] `CHANGELOG.md` 0.3.0 entry.
- [x] `docs/llvm.md`, `docs/llvm-exceptions.md`, `docs/llvm-text.md`,
      `docs/llvm-moreta.md`, `docs/llvm-concurrency.md`.
- [x] `README.md` updated for the broader LLVM preview.

## Known limitations

- C backend remains sequential and default; it does not grow moreta/concurrency.
- LLVM task objects use async per-call processes, not a persistent worker.
- Full main-process termination and region-call timeout supervision are deferred.
- Wide text and some conformance edge cases remain unsupported.
- The LLVM runtime ABI is internal to this compiler/runtime pair.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.3-dev -m "Merge LLVM concurrency preview for 0.3.0"
git tag -a v0.3.0 -m "v0.3.0: LLVM concurrency preview"
git push origin main
git push origin v0.3.0
```

## After 0.3

1. Persistent task worker and task shutdown semantics.
2. Full main-process termination and region-call timeout supervision.
3. Wide text.
4. Remaining conformance edge cases and performance/debug metadata.
