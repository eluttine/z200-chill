# 1.9.0 release checklist

Release focus: **diagnostics, benchmark tooling, and DWARF variables**.

## Scope

- [x] `benchmarks/procedure-call` for recursion and call overhead.
- [x] `benchmarks/record-update` for structure arrays and field access.
- [x] `--format json` benchmark output.
- [x] Benchmark regression baselines (`--save-baseline`, `--baseline`,
  `--max-regression`).
- [x] Detailed LLVM deadlock diagnostics with blocked counts.
- [x] `Z200C_STEP_REPORT=1` step-limit reporting in interpreter and runtime.
- [x] DWARF scalar locals, globals, and parameters.
- [x] DWARF single-dimension scalar array types.
- [x] Full debug-info emission and automatic LTO disable for debug builds.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.9.0`.
- [x] `CHANGELOG.md` 1.9.0 entry.
- [x] `docs/debug-info.md`, `docs/concurrency.md`, `docs/llvm-concurrency.md`,
  `benchmarks/README.md`, `docs/performance.md`, and `TODO.md` updated.

## Known limitations

- DWARF composite coverage is limited to scalar arrays.
- Parameters are described as variables, not argument locations.
- Benchmark baselines are local reference points.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.9-dev -m "Release 1.9.0"
git tag -a v1.9.0 -m "v1.9.0: diagnostics, benchmark tooling, and DWARF variables"
git push origin main
git push origin v1.9.0
git push origin 1.9-dev
```
