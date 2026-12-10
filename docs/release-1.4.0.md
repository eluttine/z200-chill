# 1.4.0 release checklist

Release focus: **multidimensional-array benchmark coverage**.

## Scope

- [x] `benchmarks/matrix-multiply`.
- [x] Stdin-controlled matrix size.
- [x] CHILL/C output verification.
- [x] Benchmark documentation coverage.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 3`
- [x] All `tests/run_ok` fixtures under `--llvm`
- [x] All `tests/run_fail` diagnostics
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.4.0`.
- [x] `CHANGELOG.md` 1.4.0 entry.
- [x] `benchmarks/README.md`, `docs/release-1.4.md` updated.

## Known limitations

- Small benchmark coverage.
- LLVM DWARF and packaging future work.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.4-dev -m "Release 1.4.0"
git tag -a v1.4.0 -m "v1.4.0: multidimensional-array benchmark"
git push origin main
git push origin v1.4.0
```
