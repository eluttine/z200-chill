# 1.13.0 release checklist

Release focus: **exception overhead and moreta debug layouts**.

## Scope

- [x] C `setjmp`/`longjmp` reference for `exception-handling`.
- [x] Moreta debug structure types for scalar/record components.
- [x] `_setjmp` handler lowering without signal-mask saves.
- [x] `llvm_uses_synchronous_setjmp` regression.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 2`
- [x] All `tests/run_ok` fixtures under `--llvm`
- [x] All `tests/run_ok` fixtures under `Z200C_LLVM_DEBUG=1`
- [x] All `tests/run_fail` diagnostics
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.13.0`.
- [x] `CHANGELOG.md` 1.13.0 entry.
- [x] `docs/debug-info.md`, `docs/llvm-exceptions.md`, `benchmarks/README.md`,
  and `TODO.md` updated.

## Known limitations

- Moreta debug layouts skip unsupported component types.
- Exception handling still uses `setjmp`/`longjmp`, not DWARF unwinding.
- Further benchmark families and harness consolidation remain.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.13-dev -m "Release 1.13.0"
git tag -a v1.13.0 -m "v1.13.0: exception overhead and moreta debug layouts"
git push origin main
git push origin v1.13.0
git push origin 1.13-dev
```
