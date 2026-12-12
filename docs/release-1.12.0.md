# 1.12.0 release checklist

Release focus: **DWARF arrays and runtime types**.

## Scope

- [x] Multidimensional array debug types with per-dimension subranges.
- [x] Multidimensional arrays of records.
- [x] Byte sizes and member layouts for runtime-backed types.
- [x] Debug builds keep LTO enabled.
- [x] `benchmarks/matrix-transpose`.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 3`
- [x] All `tests/run_ok` fixtures under `--llvm`
- [x] All `tests/run_ok` fixtures under `Z200C_LLVM_DEBUG=1`
- [x] All `tests/run_fail` diagnostics
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.12.0`.
- [x] `CHANGELOG.md` 1.12.0 entry.
- [x] `docs/debug-info.md`, `docs/install.md`, `benchmarks/README.md`, and
  `TODO.md` updated.

## Known limitations

- Moreta debug layouts remain opaque.
- Runtime member names mirror the C runtime header.
- Debug information remains line-table plus variables/types, not full source
  structure reconstruction.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.12-dev -m "Release 1.12.0"
git tag -a v1.12.0 -m "v1.12.0: DWARF arrays and runtime types"
git push origin main
git push origin v1.12.0
git push origin 1.12-dev
```
