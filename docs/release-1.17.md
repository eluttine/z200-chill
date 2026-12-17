# 1.17 development plan

Branch: `1.17-dev`

Release focus: **LLVM action completeness**.

## Completed

- Runtime-parameterized array and string mode arguments in `SIZE`, `UPPER`,
  `LOWER`, and `LENGTH`, with runtime bound validation, including unbounded
  `CHARS`/`WCHARS`/`BOOLS` origins.
- Tagged and tag-less variant structure modes and parameterized `SIZE` mode
  arguments, including runtime `TAGFAIL` for unmatched alternatives and
  tag-checked variant field access/assignment for tagged variants.
- LLVM multiple assignment for aggregate array and record targets.
- LLVM `GOTO` across nested cleanup scopes, including cleanup/handler/deadline
  unwinding for loops, timing actions, handled blocks, and labelled actions.
- Control-flow scoping rejects jumps into nested or sibling action scopes.
- Labelled-action cleanup mark dominance fix.

## Accumulating

- Association/file model completion.
- Moreta visibility and scheduler guarantees.
- `TAGFAIL`/`THIS_FAIL` exception paths.
