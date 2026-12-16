# 1.17 development plan

Branch: `1.17-dev`

Release focus: **LLVM action completeness**.

## Completed

- LLVM multiple assignment for aggregate array and record targets.
- LLVM `GOTO` across nested cleanup scopes, including cleanup/handler/deadline
  unwinding for loops, timing actions, handled blocks, and labelled actions.
- Control-flow scoping rejects jumps into nested or sibling action scopes.
- Labelled-action cleanup mark dominance fix.

## Accumulating

- Runtime-parameterized mode arguments and unbounded string bounds.
- Association/file model completion.
- Moreta visibility and scheduler guarantees.
- `TAGFAIL`/`THIS_FAIL` exception paths.
