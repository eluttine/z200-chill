# 0.9.0 release checklist

Release focus: **observability and developer experience**.

## Scope

- [x] LLVM statement source locations.
- [x] `file:line:column` prefixes in runtime failures and unhandled exceptions.
- [x] Source-location regression test.
- [x] `Z200C_LLVM_OPT=-O0` / `-O2` optimizer smoke test.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.9.0`.
- [x] `CHANGELOG.md` 0.9.0 entry.
- [x] `docs/release-0.9.md` and `docs/llvm.md` updated.

## Known limitations

- Process stack-overflow diagnostics.
- Deeper moreta interface inheritance/visibility validation.
- Complete association/file models.
- C backend remains sequential and default.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.9-dev -m "Merge observability work for 0.9.0"
git tag -a v0.9.0 -m "v0.9.0: observability and developer experience"
git push origin main
git push origin v0.9.0
```
