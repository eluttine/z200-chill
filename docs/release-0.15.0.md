# 0.15.0 release checklist

Release focus: **1.0 readiness and conformance boundary**.

## Scope

- [x] Supported-subset conformance statement.
- [x] Grant-file schema freeze policy.
- [x] LLVM runtime ABI freeze policy.
- [x] Default-backend decision.
- [x] Moreta visibility 1.0 scope.
- [x] Association/file-model 1.0 scope.
- [x] Performance baseline.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] All `tests/run_ok` fixtures compile and run under `--llvm`
- [x] All `tests/run_fail` diagnostics match under `--llvm`
- [x] External `corrected/all-examples*.ch` LLVM compile
- [x] External finite/bounded LLVM runs
- [x] `examples/pipeline` LLVM run
- [x] Performance baseline recorded

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.15.0`.
- [x] `CHANGELOG.md` 0.15.0 entry.
- [x] `docs/conformance.md`, `docs/backend-default.md`,
  `docs/runtime-abi.md`, `docs/grant-file.md`, `docs/moreta-visibility-design.md`,
  `docs/association-file-design.md`, and `docs/performance.md` added/updated.

## Known limitations

- Implementation edge cases for the frozen 1.0 scope.
- C backend remains sequential and default during 0.x.
- LLVM runtime ABI remains internal until 1.0.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.15-dev -m "Merge 1.0 readiness documentation for 0.15.0"
git tag -a v0.15.0 -m "v0.15.0: 1.0 readiness and conformance boundary"
git push origin main
git push origin v0.15.0
```
