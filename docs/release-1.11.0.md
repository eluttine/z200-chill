# 1.11.0 release checklist

Release focus: **DWARF records and benchmark breadth**.

## Scope

- [x] DWARF structure types with scalar and nested-record fields.
- [x] Member names, sizes, and offsets.
- [x] Single-dimension arrays of records.
- [x] Named opaque types for runtime-backed values.
- [x] `benchmarks/array-copy`.
- [x] `benchmarks/exception-handling` (CHILL-only).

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.11.0`.
- [x] `CHANGELOG.md` 1.11.0 entry.
- [x] `docs/debug-info.md`, `benchmarks/README.md`, and `TODO.md` updated.

## Known limitations

- Opaque runtime types carry no members or size.
- Multidimensional arrays are described as flattened single-dimension arrays.
- Debug builds still disable LTO.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.11-dev -m "Release 1.11.0"
git tag -a v1.11.0 -m "v1.11.0: DWARF records and benchmark breadth"
git push origin main
git push origin v1.11.0
git push origin 1.11-dev
```
