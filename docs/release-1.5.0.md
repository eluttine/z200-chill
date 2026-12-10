# 1.5.0 release checklist

Release focus: **benchmark coverage and LLVM performance**.

## Scope

- [x] Text, moreta, allocation, concurrency, matrix, and array benchmarks.
- [x] Input-driven and CHILL-only benchmark support.
- [x] LLVM alloca hoisting for loops.
- [x] LLVM LTO enabled by default.
- [x] Installation/runtime packaging documentation.
- [x] Alloca and LTO regression tests.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 2`
- [x] All `tests/run_ok` fixtures under `--llvm`
- [x] All `tests/run_fail` diagnostics
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.5.0`.
- [x] `CHANGELOG.md` 1.5.0 entry.
- [x] `benchmarks/README.md`, `docs/performance.md`, `docs/install.md`,
  `docs/llvm.md`, and `docs/release-1.5.md` updated.

## Known limitations

- Microbenchmarks only.
- LLVM DWARF/debug metadata future work.
- Post-1.0 semantic extensions remain future work.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.5-dev -m "Release 1.5.0"
git tag -a v1.5.0 -m "v1.5.0: benchmarks and LLVM performance"
git push origin main
git push origin v1.5.0
```
