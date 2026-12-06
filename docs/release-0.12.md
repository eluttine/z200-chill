# 0.12 development plan

Status: **complete**. Release checklist: [release-0.12.0.md](release-0.12.0.md).

Branch: `0.12-dev`

Release focus: **conformance expansion for moreta interfaces and associations**.

## Goals

1. [x] Lock in multiple-interface inheritance and `IMPLEMENTS` matching.
2. [x] Lock in association attribute behavior and parameterless `MODIFY`.
3. Deferred: deeper visibility/association hardening.
4. Deferred: further optimizer/performance coverage.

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
