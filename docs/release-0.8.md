# 0.8 development plan

Status: **complete**. Release checklist: [release-0.8.0.md](release-0.8.0.md).

Branch: `0.8-dev`

Release focus: **semantic completeness and observability**.

## Goals

1. Per-field `Undefined` tracking for local structures.
2. Deeper moreta visibility/interface rules.
3. More complete association/file models.
4. LLVM debug/source-location observability if time permits.

## Completed

- Local structure `Undefined` tracking now uses per-leaf-path runtime flags:
  - assigning `s.x` defines only `s.x`;
  - reading uninitialized `s.y` fails with `UNDEFINED: undefined value`;
  - whole-structure assignment marks all leaf paths defined;
  - field assignment marks the assigned path and descendants.
- Added `run_fail/partial_struct_undefined.ch`.
- Module-global structure fields use runtime defined flags, including def-use
  ordering: reading before assignment fails even if the field is assigned later.
- Added `run_fail/global_partial_struct_undefined.ch` and
  `run_fail/global_struct_order.ch`.
- Taking an address marks the referenced field/path defined, so reference-based
  writes do not trigger false positives.

## Remaining

1. Moreta visibility/interface completeness.
3. Association/file model completeness.
4. Debug/source-location support.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, external finite/bounded examples, and
`examples/pipeline`.
