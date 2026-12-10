# 1.1.0 release checklist

Release focus: **post-1.0 developer experience and automation**.

## Scope

- [x] Repeatable benchmark script.
- [x] `-O0` / `-O2` pipeline measurements.
- [x] Optional external finite example measurement.
- [x] Performance documentation update.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench.sh` runs successfully
- [x] All `tests/run_ok` fixtures compile and run under `--llvm`
- [x] All `tests/run_fail` diagnostics match under `--llvm`
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.1.0`.
- [x] `CHANGELOG.md` 1.1.0 entry.
- [x] `docs/performance.md` and `docs/release-1.1.md` updated.

## Known limitations

- LLVM DWARF/debug metadata.
- Package/installation story.
- Post-1.0 semantic extensions.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.1-dev -m "Release 1.1.0"
git tag -a v1.1.0 -m "v1.1.0: benchmark automation"
git push origin main
git push origin v1.1.0
```
