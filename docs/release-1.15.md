# 1.15 development plan

Status: **complete**. Release checklist: [release-1.15.0.md](release-1.15.0.md).

Branch: `1.15-dev`

Release focus: **complete predefined names, time supervision, and procedure
assertions**.

## Completed

- `EOLN(text)` value routine.
- Named and inline mode arguments for `SIZE`, `UPPER`, `LOWER`, and `LENGTH`.
- Debug/regression fixtures for `EOLN` and mode arguments.
- Appendix III predefined-name and exception-name inventory.
- `ALLOCATEFAIL`/`SPACEFAIL` storage exceptions and LLVM allocation null checks.
- `WAIT` and `EXPIRED` timing routines, with `TIMERFAIL` when no supervision is
  active.
- `INTTIME` action and declared `TIME`/`DURATION` locations in LLVM.
- Procedure `PRE`/`POST` conditions raising `PREFAIL`/`POSTFAIL`.
- C backend scalar value, powerset, string-length, and math predefined routines.
- `MODIFY` parameter lists raising `MODIFYFAIL`.

## Remaining

- `GOTO` action.
- Text/IO and association/access library completion.
- Moreta visibility and scheduler guarantees.
- C-backend parity for text/IO, locations, and remaining routines.
- Runtime-parameterized mode arguments and unbounded string bounds.
