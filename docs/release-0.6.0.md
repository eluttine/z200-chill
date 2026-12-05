# 0.6.0 release checklist

Release focus: **backend maturity and runtime ABI stabilization**. The C backend
remains the default native backend.

## Scope

- [x] Explicit CLI backend selection.
- [x] `Chill.toml` backend selection.
- [x] `--llvm` compatibility alias.
- [x] LLVM runtime ABI version and startup check.
- [x] Runtime ABI documentation.
- [x] Missing LLVM compiler diagnostic test.
- [x] Shared C/LLVM backend matrix test.
- [x] Support documentation refresh.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] All `tests/run_ok` fixtures compile and run under `--llvm`
- [x] All `tests/run_fail` diagnostics match under `--llvm`
- [x] External `corrected/all-examples*.ch` LLVM compile
- [x] External finite/bounded LLVM runs
- [x] `examples/pipeline` LLVM run

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `0.6.0`.
- [x] `CHANGELOG.md` 0.6.0 entry.
- [x] `docs/release-0.6.md`, `docs/runtime-abi.md`, and support docs updated.

## Known limitations

- C backend remains sequential and default.
- LLVM bit strings are limited to 512 bits.
- Undefined tracking remains conservative.
- Semantic-hardening candidates are deferred to 0.7.

## Merge and tag

```sh
git switch main
git merge --no-ff 0.6-dev -m "Merge backend maturity work for 0.6.0"
git tag -a v0.6.0 -m "v0.6.0: backend maturity and runtime ABI"
git push origin main
git push origin v0.6.0
```
