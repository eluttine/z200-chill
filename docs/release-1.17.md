# 1.17 development plan

Status: **complete**. Release checklist: [release-1.17.0.md](release-1.17.0.md).

Branch: `1.17-dev`

Release focus: **LLVM action completeness**.

## Completed

- Scheduler fairness/priority guarantees: FIFO round-robin fairness, task-worker
  yielding between jobs, priority ordering for events, signals, buffers, delayed
  senders, `RECEIVE CASE` selection, and task call `PRIORITY`.
- Moreta visibility/interface rules: complete public/internal/private component
  inheritance and hiding rules, cross-module internal access, `INCOMPLETE`/
  `REIMPLEMENT`/`FINAL` procedure validation, interface requirements and
  structural mode-component matching, base-mode call visibility, and grant-file
  preservation of visibility/procedure flags.
- Generalized association/access record modes (scalar/range, FLOAT, BOOL,
  CHAR/WCHAR, BOOLS, sets/powersets, references/rows, NULL-only PTR, assignable
  module modes, fixed structures and nested string/bit-string/reference
  composites, fixed arrays including arrays of strings and structures, and
  explicit variable-length DYNAMIC records) in interpreter and LLVM.
- Main module body as a cooperative scheduler coroutine in interpreter and
  LLVM runtime.
- Full variant structure tuple semantics (positional/labelled tagged and
  tag-less variants, `.field` labels, grouped equivalent fields) in interpreter
  and LLVM.
- Runtime `THIS_FAIL` for `THIS` evaluated outside a process or in a task
  location, in interpreter and LLVM.
- Association/file model completion: explicit attributes, `MODIFY` mutation,
  `CONNECT` checks, connection ownership/implicit disconnect, and sequential
  `WRITEONLY` truncation in interpreter and LLVM.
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

- None; released as `v1.17.0`.
