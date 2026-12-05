# 0.7.0 release checklist

Release focus: **semantic hardening**.

## Scope

- [x] Arbitrary-length LLVM bit strings.
- [x] Bit-string ownership reuses string cleanup/assignment paths.
- [x] 600-bit bit-string regression coverage.
- [x] Local `Undefined` flags for scalar/range/bit/structure values.
- [x] `UNDEFINED` read failures and `run_fail/local_undefined.ch`.
- [x] Documentation updates.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.7.0`.
- [x] `CHANGELOG.md` 0.7.0 entry.
- [x] `docs/release-0.7.md`, `docs/llvm.md`, and `docs/subset.md` updated.

## Known limitations

- Per-field partial-structure `Undefined` tracking.
- Deeper moreta visibility/interface rules.
- Complete association/file models.
- C backend remains sequential and default.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.7-dev -m "Merge semantic hardening for 0.7.0"
git tag -a v0.7.0 -m "v0.7.0: semantic hardening"
git push origin main
git push origin v0.7.0
```
