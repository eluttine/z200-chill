# 0.12 development plan

Branch: `0.12-dev`

Release focus: **conformance expansion for moreta interfaces and associations**.

## Goals

1. Lock in multiple-interface inheritance and `IMPLEMENTS` matching.
2. Lock in association attribute behavior and parameterless `MODIFY`.
3. Continue visibility/association hardening if time permits.
4. Further optimizer/performance coverage if time permits.

## Completed

- `interface_multiple_inheritance.ch`: `INTERFACE I3 BASED_ON I1, I2` implemented by
  a spec/body module.
- `association_attributes.ch`: `EXISTING`, `READABLE`, `WRITEABLE`, `INDEXABLE`,
  `SEQUENCIBLE`, `VARIABLE`, parameterless `MODIFY`, and dissociation behavior.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, external finite/bounded examples, and
`examples/pipeline`.
