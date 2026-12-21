# TODO

Post-1.0 work is tracked here. Items outside the 1.0 contract in
[docs/conformance.md](docs/conformance.md) are extensions, not regressions.

## Status

- Interpreter remains the semantic reference.
- LLVM is the default native backend since 1.0.
- C is the explicit portable fallback (`--backend=c`).
- Grant-file schema 1 and LLVM runtime ABI 1 are frozen for 1.0.
- Moreta visibility and association/file handling are frozen at their documented
  1.0 scope.

## Verification gate

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

CI also installs clang and runs default/backend-smoke commands so LLVM tests are not
silently skipped.

## 1.x priorities

- [x] LLVM debug/DWARF source metadata (line tables and subprogram names; see
      [docs/debug-info.md](docs/debug-info.md)).
- [x] LLVM scalar local-variable debug metadata.
- [x] LLVM scalar module-global debug metadata.
- [x] LLVM array debug metadata for single-dimension scalar arrays.
- [x] LLVM record debug metadata for all-scalar records.
- [x] LLVM nested-record debug metadata.
- [x] LLVM array-of-record debug metadata.
- [x] LLVM named opaque debug types for text, powerset, and runtime values.
- [x] LLVM multidimensional array debug metadata.
- [x] LLVM runtime-backed type sizes.
- [x] LLVM detailed runtime-type members.
- [x] LLVM moreta type layout debug metadata.
- [x] Debug metadata with LTO enabled.
- [x] Automated performance benchmark suite beyond the reference baseline
      (see [benchmarks/README.md](benchmarks/README.md)).
- [x] Benchmark memory/RSS metrics (peak `VmHWM` per run).
- [x] Local benchmark regression baselines.
- [ ] Further benchmark workload families.
- [x] LLVM skip-check consolidation in `tests/cli.rs`.
- [ ] Further test-harness consolidation in `tests/cli.rs`.
- [x] Z.200 clause conformance matrix (see
      [docs/z200-conformance.md](docs/z200-conformance.md)).
- [x] Predefined value routines (`ABS`, `PRED`, `SUCC`, `NUM`, `CARD`, `MAX`,
      `MIN`, `LENGTH`, layout-based `SIZE`, `UPPER`/`LOWER`, math).
- [x] Compiler directive clauses accepted as trivia.
- [x] `EOLN` predefined routine.
- [x] Named and inline mode arguments in predefined routines.
- [x] All Appendix III.2 predefined routines (`INTTIME` completes the list).
- [x] Freeze C backend supported subset and keep `tests/native_run_ok.txt` gate.
- [x] Procedure `PRE`/`POST` conditions (`PREFAIL`/`POSTFAIL`).
- [x] Runtime-parameterized array/string mode arguments.
- [x] Unbounded string mode bounds.
- [x] Tagged variant-structure parameterized mode arguments (`SIZE`).
- [x] Tagged variant field runtime access/assignment (`TAGFAIL`).
- [x] Tag-less parameterized structure modes (`SIZE`).
- [x] `TAGFAIL` for unmatched parameterized variant structure alternatives.
- [x] `THIS_FAIL` runtime path for task locations and outside-process `THIS`.
- [x] Improve process/runtime diagnostics for deadlocks and step-limited runs.
- [x] Package/installation story for the compiler and runtime.
- [x] Full structure/variant tuple semantics.
- [ ] More seed examples covering interface inheritance, undefined tracking, and
      concurrency edge cases.

## Post-1.0 semantic extensions

These require design updates before implementation:

- [x] Moreta visibility/interface rules beyond the frozen 1.0 model (component visibility inheritance/hiding, interface `INCOMPLETE`/`REIMPLEMENT`/`FINAL` rules, abstract/final/assignable consistency, grant visibility flags, and cross-package `BASED_ON`/`IMPLEMENTS`/abstract/final/assignable metadata; static dispatch remains).
- [x] Association attribute model, `MODIFY` mutation, connection ownership, and truncation.
- [x] Generalized association/file record modes beyond line records (scalar, strings/bit strings, sets/powersets, references/rows, NULL-only PTR, assignable module modes, fixed/nested structure/array composites, explicit variable-length DYNAMIC; variant/dynamic parameterized records and non-value fields excluded).
- [x] Scheduler fairness/priority guarantees (FIFO round-robin fairness, task-worker yielding, event/signal/buffer/delayed-sender priorities, cross-alternative receive priority, task call `PRIORITY`).
- [x] Main module body as a coroutine.
- [x] Full timeoutable process model (nested time supervisions, handler matching, cooperative WAIT/EXPIRED, AFTER DELAY, timeoutable waits, CYCLE checks) in interpreter and LLVM.
- [ ] Additional Z.200 conformance outside the documented subset.
