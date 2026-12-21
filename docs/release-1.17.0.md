# 1.17.0 release checklist

Release focus: **LLVM action completeness and conformance**.

## Scope

- [x] Main module body executes as a cooperative scheduler coroutine.
- [x] Full variant structure tuple semantics and variant field/tag checks.
- [x] Runtime-parameterized array/string and variant mode arguments.
- [x] Generalized and composite `ACCESS` record modes, including DYNAMIC,
      references/rows, sets/powersets, assignable module values, and NULL-only PTR.
- [x] Association/file attribute, `MODIFY`, connection, and truncation model.
- [x] Moreta visibility/interface rules, `INCOMPLETE`/`REIMPLEMENT`/`FINAL`
      validation, inherited visibility, and interface matching.
- [x] Scheduler fairness and priority guarantees, including task call `PRIORITY`.
- [x] LLVM `GOTO` cleanup-scope unwinding and aggregate multiple assignment.
- [x] `THIS_FAIL` runtime path outside process/task context.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 2`
- [x] `scripts/check_fixtures.sh`
- [x] All `tests/run_ok` fixtures under `--llvm`
- [x] All `tests/run_fail` diagnostics
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.17.0`.
- [x] `CHANGELOG.md` 1.17.0 entry with known limitations.
- [x] `docs/conformance.md`, `docs/z200-conformance.md`,
  `docs/release-1.17.md`, `TODO.md` updated.

## Known limitations

- Cooperative single-threaded scheduler; no OS-thread parallelism or full
  timeoutable-process model.
- Static moreta dispatch; cross-package grant metadata for `BASED_ON`/abstract/
  final/assignable remains out of grant schema 1.
- Record modes exclude variant-structure/dynamic parameterized modes, non-null
  `PTR`, abstract/non-assignable moreta, and non-value fields.
- Nested `REF`/`ROW`, full storage lifetime, and full piecewise remote execution
  remain outside the documented subset.
- C backend remains frozen and intentionally partial.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.17-dev -m "Release 1.17.0"
git tag -a v1.17.0 -m "v1.17.0: LLVM action completeness and conformance"
git push origin main
git push origin v1.17.0
git push origin 1.17-dev
```
