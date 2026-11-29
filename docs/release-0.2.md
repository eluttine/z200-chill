# 0.2.0 release checklist

Scope: **LLVM preview** release. The C backend remains the default.

## Must have

- [ ] C backend behavior unchanged.
- [ ] LLVM covers the documented sequential/static subset in `docs/llvm.md`.
- [ ] LLVM unsupported features fail with clear diagnostics.
- [ ] LLVM ownership tests report `live-payloads: 0` with `Z200C_RC_STATS=1`.
- [x] `RANGE` codegen is implemented in LLVM.
- [ ] Full gate passes:
  ```sh
  cargo fmt --all --check
  cargo clippy --all-targets -- -D warnings
  cargo test --all
  ```
- [ ] `Cargo.toml` version bumped to `0.2.0`.
- [ ] `CHANGELOG.md` finalized.
- [ ] `docs/llvm.md`, `docs/backend.md`, and READMEs reflect the release scope.

## Explicitly deferred

- LLVM text and formatting.
- LLVM exception frames and handlers.
- LLVM sets and powersets.
- LLVM module/grant linking.
- LLVM moreta object modes, base-mode dispatch, and concurrency.
- Native performance optimization, debug info, and source maps.
- The infinite example-32 concurrent region workload.

## Merge and tag

```sh
git switch main
git merge --no-ff llvm-backend
git tag -a v0.2.0 -m "v0.2.0: LLVM preview backend"
git push origin main
git push origin v0.2.0
```
