# 1.15 development plan

Branch: `1.15-dev`

Release focus: **remaining standard predefined routines**.

This branch accumulates changes before the next release.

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

## Accumulating

- Mode-name arguments in predefined routines.
- `INTTIME`, `WAIT`, `EXPIRED` time-supervision routines.
- Text/IO and association/access library completion.
- `GOTO` action.
- Moreta visibility and scheduler guarantees.
