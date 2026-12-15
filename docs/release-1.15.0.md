# 1.15.0 release checklist

Release focus: **complete predefined names, time supervision, and procedure
assertions**.

## Scope

- [x] All Appendix III.2 predefined names in interpreter and LLVM.
- [x] Named and inline mode arguments.
- [x] `EOLN`, `WAIT`, `EXPIRED`, `INTTIME`.
- [x] `TIME`/`DURATION` locations in LLVM.
- [x] Procedure `PRE`/`POST` conditions and `PREFAIL`/`POSTFAIL`.
- [x] `ALLOCATEFAIL`/`SPACEFAIL`/`MODIFYFAIL`/`TIMERFAIL` exception paths.
- [x] C backend scalar, powerset, length, and math predefined routines.
- [x] Appendices III.2/III.3 inventory.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.15.0`.
- [x] `CHANGELOG.md` 1.15.0 entry.
- [x] `docs/conformance.md`, `docs/z200-conformance.md`, `docs/z200-predefined.md`,
  `TODO.md` updated.

## Known limitations

- `GOTO` still missing.
- Association/file semantics simplified.
- `TAGFAIL`/`THIS_FAIL` not reachable or missing in current subset.
- C backend is still a partial fallback.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.15-dev -m "Release 1.15.0"
git tag -a v1.15.0 -m "v1.15.0: predefined names, time supervision, and procedure assertions"
git push origin main
git push origin v1.15.0
git push origin 1.15-dev
```
