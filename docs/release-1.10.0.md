# 1.10.0 release checklist

Release focus: **LLVM call overhead**.

## Scope

- [x] Drop cleanup marks/runs from functions with no cleanup pushes or handlers.
- [x] Drop handler save/restore from functions that install no handler.
- [x] Fold duplicate integer range checks.
- [x] `llvm_strips_unused_bookkeeping` regression.
- [x] `llvm_avoids_redundant_integer_checks` regression.
- [x] `procedure-call` improved to roughly 4.4x C locally.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 3`
- [x] All `tests/run_ok` fixtures under `--llvm`
- [x] All `tests/run_ok` fixtures under `Z200C_LLVM_DEBUG=1`
- [x] All `tests/run_fail` diagnostics
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.10.0`.
- [x] `CHANGELOG.md` 1.10.0 entry.
- [x] `docs/performance.md` and `docs/release-1.10.md` updated.

## Known limitations

- Procedure-call overhead remains dominated by overflow checks and source
  locations.
- DWARF records and remaining composite modes are still future work.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.10-dev -m "Release 1.10.0"
git tag -a v1.10.0 -m "v1.10.0: LLVM call overhead"
git push origin main
git push origin v1.10.0
git push origin 1.10-dev
```
