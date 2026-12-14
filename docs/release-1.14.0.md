# 1.14.0 release checklist

Release focus: **Z.200 conformance foundation**.

## Scope

- [x] Z.200 clause conformance matrix.
- [x] Compiler directive clauses as lexer trivia.
- [x] Predefined value routines: ABS/PRED/SUCC/NUM/CARD/MAX/MIN/LENGTH/SIZE/
  UPPER/LOWER and floating-point math.
- [x] `benchmarks/array-search`.
- [x] `skip_without_llvm!` test consolidation.
- [x] `scripts/check_fixtures.sh`.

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

- [x] `Cargo.toml` and `Cargo.lock` bumped to `1.14.0`.
- [x] `CHANGELOG.md` 1.14.0 entry.
- [x] `docs/conformance.md`, `docs/z200-conformance.md`, `benchmarks/README.md`,
  `AGENTS.md`, and `TODO.md` updated.

## Known limitations

- Mode-name arguments for SIZE/UPPER/LOWER/LENGTH are not implemented.
- Text/IO and association/access libraries remain partial.
- `GOTO` is not implemented.
- Moreta visibility and scheduler guarantees remain partial.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.14-dev -m "Release 1.14.0"
git tag -a v1.14.0 -m "v1.14.0: Z.200 conformance foundation"
git push origin main
git push origin v1.14.0
git push origin 1.14-dev
```
