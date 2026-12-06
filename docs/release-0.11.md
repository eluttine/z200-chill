# 0.11 development plan

Status: **complete**. Release checklist: [release-0.11.0.md](release-0.11.0.md).

Branch: `0.11-dev`

Release focus: **moreta interface and visibility hardening**.

## Goals

1. [x] Lock in inherited interface `IMPLEMENTS` matching.
2. Deferred: deeper interface/visibility validation.
3. Deferred: association/file model improvements.
4. Deferred: further optimizer/performance coverage.

## Completed

- Added `interface_inheritance_chain.ch`, covering:
  - `INTERFACE I2 BASED_ON I1`,
  - a spec/body module implementing `I2`,
  - inherited interface components required by `IMPLEMENTS`.
- Documented that inherited interface components participate in implementation
  matching.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, external finite/bounded examples, and
`examples/pipeline`.
