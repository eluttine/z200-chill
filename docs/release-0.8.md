# 0.8 development plan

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
- Module-global structure fields are tracked statically: a never-assigned leaf
  field fails when read, even if another field was assigned.
- Added `run_fail/global_partial_struct_undefined.ch`.

## Remaining

1. Runtime def-use ordering for module-global structure fields.
2. Moreta visibility/interface completeness.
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
