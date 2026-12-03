# 0.4 development plan

Status: **complete**. Release checklist: [release-0.4.0.md](release-0.4.0.md).

Branch: `0.4-dev`

Release focus: hardening the LLVM concurrency preview and closing the remaining
semantic gaps left after 0.3.

## Goals

1. Persistent task worker processes and task shutdown semantics.
2. Full main-process termination.
3. Region-call timeout supervision.
4. Wide text (`WTEXT`).
5. Conformance edge cases and performance/debug metadata.

## Constraints

- C backend remains the default and does not grow moreta/concurrency features.
- Interpreter remains the semantic reference.
- LLVM remains opt-in via `z200c compile --llvm`.
- Add focused regression tests for every semantic change.

## Immediate next slice

Direct task field access now takes the per-object lock, and task methods keep
that lock across `DELAY`. Process `LOC` parameters now copy in and write back.
Nested body modules export declarations into the enclosing reach. Integer `**`
is supported with runtime `OVERFLOW` checks. Struct types referenced only by
checked method locals or inherited nested modes are now emitted. Handled `BEGIN`
block declarations are visible to their handler actions. Arrays of references and
module-mode objects are supported. Bit strings up to 512 bits are supported with
`NOT`, `AND`, `OR`, `XOR`, concatenation, and comparisons. `WTEXT` locations
compile through the UTF-8-backed text runtime; assignment, writing, reading,
padding widths, editing/IO codes, and text indices are UTF-8 code-point aware. Shutdown now reports deadlocks for blocked
event, signal, buffer, region, and task-lock waiters, not only receivers. Region
and task methods alias event/buffer components to object storage, so waits stay
visible across method calls and `DELAY` handoffs. `DO WHILE`/`DO FOR` yield at
the loop check, matching the interpreter's final-iteration scheduling. All
`tests/run_ok` programs now compile and run under `--llvm` (with virtual time and
a process-step bound for concurrency fixtures). Task objects now use one
long-lived worker process per object with a FIFO job queue; idle workers block on
the scheduler, and program shutdown drains queued jobs before stopping workers.
Fixed/varying `CHARS`, `WCHARS`, `TEXT`, `WTEXT`, and `BOOLS` length checks now
fail at runtime with interpreter-style diagnostics. Float division by zero,
`TERMINATE` of `NULL`, record-index ranges, text access modes, array-slice
bounds, unassigned `OUT` parameters, never-written module structure values, and
unhandled-exception diagnostics now match the interpreter wording. Region/task
lock waits now honor the active timeout deadline and run enclosing `TIMEOUT`
actions. A `STOP` in the main module body terminates the program, stops running
spawned work, and skips the shutdown deadlock check.
See [llvm-task-workers.md](llvm-task-workers.md). `TERMINATE` and scope-exit
destruction cancel queued task jobs and stop the worker after any in-flight job
finishes.

## Verification baseline

```
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

External targets:

- `corrected/all-examples*.ch` LLVM compile
- finite/bounded external runs
- `examples/pipeline`

## Release

Follow `docs/release-0.3.md` as the checklist template once the goals are done.
