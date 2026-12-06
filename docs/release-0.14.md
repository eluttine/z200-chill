# 0.14 development plan

Status: **complete**. Release checklist: [release-0.14.0.md](release-0.14.0.md).

Branch: `0.14-dev`

Release focus: **moreta interface mode matching**.

## Goals

1. [x] Structural matching for interface mode components.
2. Deferred: deeper moreta visibility/interface hardening.
3. Deferred: further optimizer/performance coverage.

## Completed

- Interface mode components are matched by name and structural equivalence rather
  than exact `ModeId`.
- Added `interface_mode_components.ch` covering structurally equivalent nested
  structures.
- Added `sema_fail/interface_mode_component_mismatch.ch` to reject incompatible
  field shapes.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, and sema/parser fixture suites, external
finite/bounded examples, and `examples/pipeline`.
