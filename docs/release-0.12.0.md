# 0.12.0 release checklist

Release focus: **moreta and association conformance expansion**.

## Scope

- [x] Multiple interface inheritance fixture.
- [x] Interface `IMPLEMENTS` matching across multiple bases.
- [x] Association attribute fixture.
- [x] Parameterless `MODIFY` fixture.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.12.0`.
- [x] `CHANGELOG.md` 0.12.0 entry.
- [x] `docs/release-0.12.md` and `docs/moreta.md` updated.

## Known limitations

- Deeper moreta interface/visibility validation.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains sequential and default.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.12-dev -m "Merge conformance expansion for 0.12.0"
git tag -a v0.12.0 -m "v0.12.0: moreta and association conformance"
git push origin main
git push origin v0.12.0
```
