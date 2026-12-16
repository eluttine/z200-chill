# 1.16 development plan

Branch: `1.16-dev`

Release focus: **C backend parity**.

This branch accumulates changes before the next release.

## Completed

- C backend `SIZE`, `UPPER`, `LOWER`, `EOLN`, and mode/string `LENGTH`, using
  semantic types for layout and bounds.
- All standard closed-dyadic compound assignments (`OR:=`, `XOR:=`, `AND:=`,
  `MOD:=`, `REM:=`, `**:=`) in interpreter and LLVM.
- `PRE`/`POST` conditions on generic procedure templates.
- Multiple assignment in interpreter and LLVM.
- `GOTO` in interpreter and same-cleanup-scope LLVM bodies.
- C backend regression for size/bounds routines.
- C backend scope freeze documented in `docs/backend.md`; `tests/native_run_ok.txt`
  expanded to 58 fixtures.

## Accumulating

- C backend text/IO and remaining predefined routines.
- `GOTO` action.
- Association/file model completion.
- Moreta visibility and scheduler guarantees.
