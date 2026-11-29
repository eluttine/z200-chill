# 0.3 development plan

Branch: `0.3-dev`

## Goals

1. LLVM exceptions and handlers.
2. LLVM `TEXT` locations and formatting.
3. LLVM module/package linking and `GRANT`/`SEIZE`.
4. Native base-mode and moreta dispatch in LLVM.
5. Finish the concurrent region workload semantics.
6. Performance and debug metadata after the feature surface stabilizes.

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
