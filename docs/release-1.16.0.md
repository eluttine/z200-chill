# 1.16.0 release checklist

Release focus: **C backend freeze and remaining action syntax**.

## Scope

- [x] C backend `SIZE`, `UPPER`, `LOWER`, `EOLN`, and mode/string `LENGTH`.
- [x] C backend scope frozen; `tests/native_run_ok.txt` expanded to 58 fixtures.
- [x] Remaining standard compound assignment operators in interpreter and LLVM.
- [x] `PRE`/`POST` on generic procedure templates.
- [x] Multiple assignment in interpreter and LLVM (aggregate array/record targets
  interpreter-only).
- [x] `GOTO` in interpreter and same-cleanup-scope LLVM bodies.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `scripts/bench_compare.py --runs 2`
- [x] `scripts/check_fixtures.sh`
- [x] All `tests/run_ok` fixtures under `--llvm`
- [x] All `tests/run_ok` fixtures under `Z200C_LLVM_DEBUG=1`
- [x] All `tests/run_fail` diagnostics
- [x] External finite/bounded examples
- [x] `examples/pipeline`

## Version and docs

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.16.0`.
- [x] `CHANGELOG.md` 1.16.0 entry.
- [x] `docs/conformance.md`, `docs/z200-conformance.md`, `docs/backend.md`,
  `TODO.md` updated.

## Known limitations

- LLVM `GOTO` across nested cleanup scopes is rejected.
- LLVM multiple assignment does not yet support aggregate array/record targets.
- Association/file semantics simplified.
- Moreta visibility and scheduler guarantees partial.
- Runtime-parameterized mode arguments and unbounded string bounds unsupported.
- `TAGFAIL` and `THIS_FAIL` not yet raised.
- C backend is frozen and intentionally partial.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.16-dev -m "Release 1.16.0"
git tag -a v1.16.0 -m "v1.16.0: C backend freeze and remaining action syntax"
git push origin main
git push origin v1.16.0
git push origin 1.16-dev
```
