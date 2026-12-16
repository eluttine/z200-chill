# 1.16 development plan

Status: **complete**. Release checklist: [release-1.16.0.md](release-1.16.0.md).

Branch: `1.16-dev`

Release focus: **C backend freeze and remaining action syntax**.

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

## Remaining

- LLVM `GOTO` across nested cleanup scopes.
- LLVM multiple assignment for aggregate array/record targets.
- Association/file model completion.
- Moreta visibility and scheduler guarantees.
- Runtime-parameterized mode arguments and unbounded string bounds.
- `TAGFAIL`/`THIS_FAIL` exception paths.
