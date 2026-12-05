# 0.6 development plan

Branch: `0.6-dev`

Release focus: **backend maturity, explicit backend selection, and runtime ABI
stabilization**.

## Goals

1. Explicit backend selection via CLI and `Chill.toml`.
2. Stabilize and document the LLVM runtime ABI.
3. Improve backend test matrix and missing-toolchain diagnostics.
4. Refresh stale language-support documentation.
5. Close one semantic hardening gap.
6. Evaluate, but do not necessarily switch, the default backend.

## Explicit backend selection

- `z200c compile --backend=c`
- `z200c compile --backend=llvm`
- `--llvm` remains an alias for `--backend=llvm`
- `[build] backend = "c" | "llvm"`
- CLI selection overrides the manifest.

## Runtime ABI work

- Version the runtime ABI.
- Separate supported entry points from internal helpers.
- Document packaging/linking expectations.
- Add ABI smoke coverage for generated LLVM and the runtime library.

## Regression work

- Add backend CLI/manifest tests.
- Exercise both backends through the shared test package helper.
- Add a missing-`clang` diagnostic test.
- Keep external finite/bounded examples and `examples/pipeline` in the gate.

## Semantic hardening candidates

1. Arbitrary-length bit strings in LLVM.
2. Full `Undefined` tracking for locals and partial structures.
3. Deeper moreta visibility/interface rules.
4. More complete association/file models.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, external finite/bounded examples, and
`examples/pipeline`.

## Release

Follow `docs/release-0.5.0.md` as the checklist template.
