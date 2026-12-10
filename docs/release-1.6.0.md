# 1.6.0 release checklist

Release focus: **LLVM debug information and floating-point benchmark coverage**.

## Scope

- [x] Opt-in DWARF line tables.
- [x] Per-function subprograms and instruction `!dbg` metadata.
- [x] `readelf` line-table regression.
- [x] Debug-information documentation.
- [x] Floating-point benchmark family.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.6.0`.
- [x] `CHANGELOG.md` 1.6.0 entry.
- [x] `docs/debug-info.md`, `docs/install.md`, `docs/llvm.md`,
  `benchmarks/README.md`, and `docs/release-1.6.md` updated.

## Known limitations

- Line-table debug info only.
- Runtime frames are not CHILL frames.
- Further benchmark and semantic work remains.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.6-dev -m "Release 1.6.0"
git tag -a v1.6.0 -m "v1.6.0: DWARF line tables and float benchmark"
git push origin main
git push origin v1.6.0
```
