# 0.11 development plan

Branch: `0.11-dev`

Release focus: **moreta interface and visibility hardening**.

## Goals

1. Lock in inherited interface `IMPLEMENTS` matching.
2. Deeper interface/visibility validation where the behavior is well-defined.
3. Association/file model improvements if time permits.
4. Further optimizer/performance coverage if time permits.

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
