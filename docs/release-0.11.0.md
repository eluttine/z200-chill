# 0.11.0 release checklist

Release focus: **moreta interface conformance coverage**.

## Scope

- [x] Inherited interface `IMPLEMENTS` matching fixture.
- [x] Interpreter and LLVM execution of the chain fixture.
- [x] Moreta documentation update.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.11.0`.
- [x] `CHANGELOG.md` 0.11.0 entry.
- [x] `docs/release-0.11.md` and `docs/moreta.md` updated.

## Known limitations

- Deeper moreta interface/visibility validation.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains sequential and default.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.11-dev -m "Merge moreta interface coverage for 0.11.0"
git tag -a v0.11.0 -m "v0.11.0: moreta interface coverage"
git push origin main
git push origin v0.11.0
```
