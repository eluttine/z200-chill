# 1.7.0 release checklist

Release focus: **debuggability and benchmark CI**.

## Scope

- [x] DWARF subprogram names from LLVM symbols.
- [x] DWARF linkage names.
- [x] Debug-info name regression.
- [x] CI benchmark-harness smoke test.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 1`
- [x] All `tests/run_ok` fixtures under `--llvm`
- [x] All `tests/run_fail` diagnostics
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.7.0`.
- [x] `CHANGELOG.md` 1.7.0 entry.
- [x] `docs/debug-info.md`, `.github/workflows/ci.yml`, and
  `docs/release-1.7.md` updated.

## Known limitations

- Line-table debug info only.
- Further debug metadata and semantic extensions remain future work.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.7-dev -m "Release 1.7.0"
git tag -a v1.7.0 -m "v1.7.0: debug names and benchmark CI"
git push origin main
git push origin v1.7.0
```
