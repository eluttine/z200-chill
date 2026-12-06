# 0.14.0 release checklist

Release focus: **moreta interface mode matching**.

## Scope

- [x] Structural matching for interface mode components.
- [x] Nested structure and array structural comparison.
- [x] Positive fixture for implementation-local nested modes.
- [x] Negative fixture for incompatible field shapes.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.14.0`.
- [x] `CHANGELOG.md` 0.14.0 entry.
- [x] `docs/release-0.14.md` and `docs/moreta.md` updated.

## Known limitations

- Deeper moreta interface/visibility validation.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains sequential and default.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.14-dev -m "Merge moreta interface mode matching for 0.14.0"
git tag -a v0.14.0 -m "v0.14.0: moreta interface mode matching"
git push origin main
git push origin v0.14.0
```
