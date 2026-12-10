# 1.8.0 release checklist

Release focus: **benchmark observability**.

## Scope

- [x] Benchmark harness reports peak RSS for CHILL and C runs.
- [x] RSS sampled from `/proc/<pid>/status` after `exec`.
- [x] `array-sum` C reference no longer has its array optimized away.
- [x] Documentation for the RSS methodology and reference rule.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.8.0`.
- [x] `CHANGELOG.md` 1.8.0 entry.
- [x] `benchmarks/README.md`, `docs/performance.md`, `TODO.md`,
  `docs/release-1.8.md` updated.

## Known limitations

- Peak-RSS sampling is Linux-only.
- RSS is a high-water mark, not total allocations.
- Further benchmark families and debug metadata remain future work.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.8-dev -m "Release 1.8.0"
git tag -a v1.8.0 -m "v1.8.0: benchmark observability"
git push origin main
git push origin v1.8.0
```
