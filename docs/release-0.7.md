# 0.7 development plan

Branch: `0.7-dev`

Release focus: **semantic hardening after backend maturity**.

## Goals

1. Arbitrary-length LLVM bit strings.
2. Full `Undefined` tracking for locals and partial structures.
3. Deeper moreta visibility/interface rules if time permits.
4. More complete association/file models if time permits.

## Completed

- LLVM bit strings now use refcounted byte strings of `0`/`1` characters,
  matching interpreter semantics and removing the 512-bit limit.
- Bit-string ownership reuses the existing string cleanup and assignment paths.
- Added arbitrary-length bit-string regression coverage.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, external finite/bounded examples, and
`examples/pipeline`.

## Release

Follow `docs/release-0.6.0.md` as the checklist template.
