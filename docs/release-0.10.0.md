# 0.10.0 release checklist

Release focus: **runtime robustness and diagnostics**.

## Scope

- [x] Guard-page process stacks.
- [x] Stack overflow diagnostics.
- [x] Fatal signal diagnostics.
- [x] Stack-overflow regression test.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.10.0`.
- [x] `CHANGELOG.md` 0.10.0 entry.
- [x] `docs/release-0.10.md` and `docs/llvm.md` updated.

## Known limitations

- Deeper moreta interface inheritance/visibility validation.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains sequential and default.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.10-dev -m "Merge runtime robustness work for 0.10.0"
git tag -a v0.10.0 -m "v0.10.0: runtime robustness and diagnostics"
git push origin main
git push origin v0.10.0
```
