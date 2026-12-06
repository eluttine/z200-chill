# 0.8.0 release checklist

Release focus: **per-field undefined tracking and diagnostics hardening**.

## Scope

- [x] Local structure per-leaf-path defined flags.
- [x] Nested local structure field paths.
- [x] Field assignment precision.
- [x] Whole-structure assignment marks all leaf paths.
- [x] Module-global structure field flags with def-use ordering.
- [x] Address-of marks referenced paths defined.
- [x] New partial-structure/global-order fixtures.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.8.0`.
- [x] `CHANGELOG.md` 0.8.0 entry.
- [x] `docs/release-0.8.md`, `docs/llvm.md`, and `docs/subset.md` updated.

## Known limitations

- Deeper moreta interface inheritance/visibility validation.
- Complete association/file models.
- LLVM debug/source-location metadata.
- C backend remains sequential and default.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.8-dev -m "Merge per-field undefined tracking for 0.8.0"
git tag -a v0.8.0 -m "v0.8.0: per-field undefined tracking"
git push origin main
git push origin v0.8.0
```
