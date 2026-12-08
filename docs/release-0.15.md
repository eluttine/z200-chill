# 0.15 development plan

Status: **complete**. Release checklist: [release-0.15.0.md](release-0.15.0.md).

Branch: `0.15-dev`

Release focus: **1.0 readiness and conformance boundary**.

## Goals

1. Define the supported-subset conformance statement.
2. Define the runtime ABI/package policy.
3. [x] Decide the default-backend direction.
4. [x] Design/freeze moreta visibility and association/file-model scope.
5. [x] Establish a performance baseline.

## Completed

- Added [conformance.md](conformance.md) with:
  - execution-model roles,
  - supported language areas,
  - backend guarantees,
  - explicit non-claims,
  - verification gate,
  - 1.0 gate criteria.
- Linked the conformance statement from the README.
- Documented the grant-file schema policy: schema numbers are independent of
  compiler versions; the format is renumbered to schema 1 at the 1.0 freeze.
- Documented the default-backend plan: C remains default during 0.x; LLVM becomes
  the default at 1.0, with explicit `--backend=c` fallback.
- Froze the 1.0 moreta visibility scope and association/file-model scope, with
  explicit non-goals.
- Added a performance baseline and regression policy in
  [performance.md](performance.md).
- Documented the LLVM runtime ABI policy:
  - internal during 0.x,
  - package-local runtime remains the supported 1.0 deployment model,
  - ABI generation 1 freezes at 1.0,
  - breaking changes increment the ABI version.

## Remaining

1. [x] Runtime ABI/package policy.
2. [x] Default-backend decision document.
3. Moreta visibility design note.
4. Association/file-model design note.
5. Performance baseline.
