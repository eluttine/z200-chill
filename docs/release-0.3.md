# 0.3 development plan

Branch: `0.3-dev`

## Goals

1. LLVM exceptions and handlers. **Done** for the sequential subset; see
   [llvm-exceptions.md](llvm-exceptions.md).
2. LLVM `TEXT` locations and formatting. Narrow text is implemented: storage,
   cleanup, assignment, structure fields, `WRITETEXT`/`READTEXT`, indexing,
   editing, and io-control codes. Text associations and wide text remain. See
   [llvm-text.md](llvm-text.md).
3. LLVM module/package linking and `GRANT`/`SEIZE`. Static linking, seized
   variables, procedures, and modes are implemented.
4. Native base-mode and moreta dispatch in LLVM. Design drafted in
   [llvm-moreta.md](llvm-moreta.md); implementation starts with static
   module-body objects.
5. Finish the concurrent region workload semantics. Interpreter work is done;
   LLVM concurrency phase 1b (scheduler, processes, `START`/`STOP`, events,
   `DELAY`/`CONTINUE`/`DELAY CASE`, `AFTER`/`AT`/`CYCLE` timers, and
   signals/receives, buffers, targeted sends, instances, region mutual
   exclusion, task-object calls, nested `START`, and deadlock reporting) is
   implemented, including deterministic virtual time and process-loop yielding
   with bounded step limits. Persistent task workers and full termination
   semantics remain future work.
   The external finite region examples compile and run. See
   [llvm-concurrency.md](llvm-concurrency.md).
6. Performance and debug metadata after the feature surface stabilizes.

## Progress

- LLVM `CAUSE`, handled actions, module/procedure handlers, `ELSE`, re-raise, runtime
  checks unwinding to handlers, and propagation across procedure calls are implemented.
- Covered by `llvm_compiles_exception_handlers` and
  `llvm_unhandled_exception_fails_cleanly` in `tests/cli.rs`.
- Process loops yield once per iteration; `Z200C_MAX_PROCESS_STEPS` bounds otherwise
  infinite runs.
- LLVM now enforces `SHORT_INT`/`INT`/`LONG_INT` widths at runtime instead of
  silently wrapping narrow arithmetic.
- LLVM `BUFFER` declarations compile as opaque storage; operations remain
  unsupported. This lets `corrected/chill-lsp/ewsd_types.ch` compile and run.
- LLVM codegen resolves program-level nested modes and aliases array components
  instead of copying them by value in moreta methods. This removed the clang
  `-O1`/`-O2` hang; LLVM builds default to `-O2` again
  (`Z200C_LLVM_OPT` overrides). The external finite region examples compile and
  run under `--llvm`.
- LLVM module-mode objects now work for the static subset: flattened inheritance,
  component initializers, constructors, destructors, methods with
  copy-in/copy-out, `SELF`, invariants, nested mode components, and heap
  `ALLOCATE`/`TERMINATE` lifetimes, base-mode calls, and top-level module-mode
  type units. `examples/showcase` runs under `--llvm`. Region/task objects
  remain.
- LLVM now supports `ASSOCIATION`/`ACCESS`, text associations, sequential and
  indexed record I/O, and text access/record sub-locations.
- LLVM now resolves `SEIZE`d modes and lowers labelled array tuples and array
  literals in expression/comparison positions.
- LLVM `SEIZE`d module variables and procedures now resolve to their defining
  module's globals, so multi-file and dependency-linked packages compile and run.
- LLVM powersets are implemented: literals/ranges, assignment, `IN`, equality,
  subset comparisons, union/intersection/difference, globals, structure fields,
  parameters, results, arrays, and cleanup.

## Resolved issue

`corrected/all-examples.ch` no longer fails with `use of undefined value Stack`.

The cause was process-name lookup: `START Producer()` searched all modules in reverse
order, so duplicate process names in later modules shadowed the current module's
process. `MainProgram4` could start `MainProgram5`'s process before that module's
objects were initialized. Process lookup now prefers the active module scope.

`tests/run_ok/process_names_are_module_scoped.ch` covers this.

The infinite example now runs without the former state error. Loop iterations yield even
when the body is a single statement, and `Z200C_MAX_PROCESS_STEPS=N` provides bounded
scheduler runs for validating otherwise infinite workloads.

## Constraints

- C backend remains the default and must not grow moreta/concurrency features.
- Interpreter remains the semantic reference.
- Add focused regression tests for every fix.
