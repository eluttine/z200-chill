# 1.0.0 release checklist

Release focus: **stable supported-subset release**.

## Scope

- [x] LLVM default backend.
- [x] `--backend=c` portable fallback.
- [x] Grant-file schema reset to 1 and frozen.
- [x] Conformance statement.
- [x] Frozen grant/ABI/default/backend/moreta/association policies.
- [x] Performance baseline.
- [x] Default-backend regression test.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.0.0`.
- [x] `CHANGELOG.md` 1.0.0 entry.
- [x] `README.md`, `docs/conformance.md`, `docs/backend.md`, `docs/llvm.md`,
  `docs/manifest.md`, `docs/backend-default.md`, and `docs/grant-file.md` updated.

## Known limitations

- Not full Z.200 conformance and not GNU CHILL compatible.
- Documented moreta visibility and association/file-model scope.
- Scheduler fairness/priority guarantees and coroutine main-process execution remain
  outside 1.0.
- Further optimizer/performance work remains future work.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.0-dev -m "Release 1.0.0"
git tag -a v1.0.0 -m "v1.0.0: stable supported-subset release"
git push origin main
git push origin v1.0.0
```
