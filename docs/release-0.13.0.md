# 0.13.0 release checklist

Release focus: **association and file-model hardening**.

## Scope

- [x] Host-permission-aware `READABLE`/`WRITEABLE`.
- [x] Interpreter and LLVM regression coverage.
- [x] Documentation update.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.13.0`.
- [x] `CHANGELOG.md` 0.13.0 entry.
- [x] `docs/release-0.13.md` and `docs/subset.md` updated.

## Known limitations

- Deeper moreta interface/visibility validation.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains sequential and default.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.13-dev -m "Merge association hardening for 0.13.0"
git tag -a v0.13.0 -m "v0.13.0: association and file-model hardening"
git push origin main
git push origin v0.13.0
```
