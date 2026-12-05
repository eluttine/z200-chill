# 0.6 development plan

Status: **complete**. Release checklist: [release-0.6.0.md](release-0.6.0.md).

Branch: `0.6-dev`

Release focus: **backend maturity, explicit backend selection, and runtime ABI
stabilization**.

## Goals

1. [x] Explicit backend selection via CLI and `Chill.toml`.
2. [x] Stabilize and document the LLVM runtime ABI.
3. Improve backend test matrix and missing-toolchain diagnostics.
4. Refresh stale language-support documentation.
5. Defer semantic hardening to 0.7.
6. Evaluate, but do not switch, the default backend.

## Explicit backend selection

- `z200c compile --backend=c`
- `z200c compile --backend=llvm`
- `--llvm` remains an alias for `--backend=llvm`
- `[build] backend = "c" | "llvm"`
- CLI selection overrides the manifest.

## Runtime ABI work

- [x] Version the runtime ABI.
- [x] Generated LLVM checks `z_runtime_abi_version()` at startup.
- [x] Document packaging/linking expectations in [runtime-abi.md](runtime-abi.md).
- [ ] Further separate supported entry points from internal helpers.

## Regression work

- [x] Add backend CLI/manifest tests.
- [x] Exercise both backends through the shared test package helper.
- [x] Add a missing-`clang` diagnostic test.
- [x] Add a shared backend matrix test.
- Keep external finite/bounded examples and `examples/pipeline` in the gate.

## Deferred to 0.7

1. [x] Arbitrary-length bit strings in LLVM.
2. Full `Undefined` tracking for locals and partial structures.
3. Deeper moreta visibility/interface rules.
4. More complete association/file models.
5. Backend default evaluation.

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
