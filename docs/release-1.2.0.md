# 1.2.0 release checklist

Release focus: **benchmark suite and language-performance comparison**.

## Scope

- [x] CHILL vs C arithmetic benchmark.
- [x] Repeatable comparison harness.
- [x] Output checksum verification.
- [x] Benchmark documentation.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 3`
- [x] All `tests/run_ok` fixtures compile and run under `--llvm`
- [x] All `tests/run_fail` diagnostics match under `--llvm`
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.2.0`.
- [x] `CHANGELOG.md` 1.2.0 entry.
- [x] `benchmarks/README.md`, `docs/performance.md`, `docs/release-1.2.md`
  updated.

## Known limitations

- Only arithmetic benchmark family so far.
- More benchmark families needed.
- LLVM DWARF and packaging remain future work.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.2-dev -m "Release 1.2.0"
git tag -a v1.2.0 -m "v1.2.0: benchmark suite"
git push origin main
git push origin v1.2.0
```
