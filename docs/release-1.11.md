# 1.11 development plan

Branch: `1.11-dev`

Release focus: **DWARF records**.

This branch accumulates changes before the next release.

## Completed

- DWARF `DICompositeType` structure types for records with scalar and nested
  record fields.
- `DIDerivedType` members with names, sizes, and byte offsets computed from the
  LLVM scalar layout.
- Single-dimension arrays of records.
- Named opaque DWARF types for runtime-backed values (text, powersets,
  associations, access, events, buffers, bits, slices, moreta).
- Record locals and module globals emit variable metadata using the new types.
- Debug regression asserts structure types, members, `local_cell`, and
  `global_cell`.
- `benchmarks/array-copy` with a C reference.
- `benchmarks/exception-handling` for raise/catch throughput (CHILL-only).

## Accumulating

- Records with nested aggregates or arrays of records.
- Text, powerset, and multidimensional array debug metadata.
- Further benchmark workload families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
