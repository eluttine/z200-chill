# 1.12 development plan

Branch: `1.12-dev`

Release focus: **DWARF array completeness**.

This branch accumulates changes before the next release.

## Completed

- DWARF multidimensional array types.
  - One `DISubrange` per CHILL dimension.
  - Scalar and record element types.
  - Local and module-global multidimensional arrays.
- Debug regression covers scalar and record multidimensional arrays.
- Byte sizes and member layouts for named runtime types (text, powerset,
  association, access, event, buffer, slice).
- Debug builds keep LTO enabled; the earlier clang crash was caused by
  line-tables-only debug emission and no longer reproduces.
- `benchmarks/matrix-transpose` with a C reference.

## Accumulating

- Detailed text/powerset members and sizes.
- Debug metadata with LTO enabled.
- Further benchmark workload families.
- Test-harness consolidation.
- Post-1.0 semantic extensions.
