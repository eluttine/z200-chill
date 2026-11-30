# Changelog

## 0.3.0

### Added

- LLVM preview backend expanded to nearly the full interpreter language surface:
  - exceptions and handlers (`CAUSE`, `ON`, `ELSE`, re-raise, runtime checks),
  - narrow `TEXT(n)` locations: assignment, `WRITETEXT`/`READTEXT`, formatting,
    indexing, editing/io-control codes, and text associations,
  - powersets and arrays of powersets,
  - associations, access modes, record I/O, and text access/record sub-locations,
  - seized module variables, procedures, and modes across linked packages,
  - labelled array literals and array literals in expression positions,
  - runtime width checks for `SHORT_INT`/`INT`/`LONG_INT`,
  - heap `ALLOCATE`/`GETSTACK`/`TERMINATE` for module modes, structures,
    scalars, strings, text, and powersets,
  - module-mode objects: inheritance, component initializers, constructors,
    destructors, methods with copy-in/copy-out, `SELF`, invariants, nested mode
    components, base-mode calls, and top-level mode units,
  - cooperative concurrency: `PROCESS`, nested `START`, `STOP`, `THIS`,
    `INSTANCE`, `EVENT`, `DELAY`, `DELAY CASE`, `CONTINUE`, timers,
    `SIGNAL`/`SEND`/`RECEIVE CASE`, `RECEIVE CASE SET`, buffers with
    capacity/priority ordering, targeted sends, region module/object locks, and
    task-object calls,
  - deadlock reporting and deterministic virtual time
    (`Z200C_VIRTUAL_TIME=1`),
  - bounded scheduling via `Z200C_MAX_PROCESS_STEPS`.
- LLVM builds default to `-O2`; `Z200C_LLVM_OPT` overrides it.
- External region examples (`corrected/all-examples*.ch`) compile under LLVM;
  finite/bounded variants run successfully.
- `examples/pipeline` runs under `--llvm`.

### Fixed

- LLVM moreta methods alias array components instead of copying them by value,
  removing a clang `-O1`/`-O2` optimization hang.
- Per-process trampolines now carry their own process pointer, fixing queued
  processes running the wrong entry.
- Process lookup prefers the active module, so duplicate process names in
  different modules do not shadow one another.
- Process loops yield at statement and loop boundaries, preventing scheduler
  starvation for non-blocking infinite loops.
- Runtime deadlock detection for blocked signal/buffer receivers.
- Nested program-level modes resolve in LLVM codegen.

### Known limitations

- The C backend remains the default native backend and intentionally stops before
  moreta and concurrency.
- LLVM task objects use async per-call processes rather than a persistent worker.
- Full main-process termination and region-call timeout supervision are deferred.
- Wide text (`WTEXT`) and some conformance edge cases remain unsupported.
- The LLVM backend is a preview; `libz200rt` and the generated ABI are not a
  stable external interface.

## 0.2.0

### Added

- LLVM preview backend for the sequential/static CHILL subset:
  - scalar modes, expressions, procedures, calls, assertions,
  - `IF`, `CASE`, `DO`, labelled `EXIT`,
  - strings and refcounted ownership cleanup,
  - arrays, multidimensional arrays, slices, and array/slice assignment,
  - named structures, structure fields, structure literals, and structure equality,
  - references, null checks, and `REF` parameters/results,
  - `IN`, `OUT`, `INOUT`, and `LOC` parameters,
  - array/struct parameters and results,
  - `SYN` integer constants and static bounds,
  - `RANGE(low:high)` storage, argument, and result checks.
- Program-level `SYNMODE`/`NEWMODE` definitions, SPEC/BODY pairing, inherited
  component modes, `SEIZE` of program-level modes, and interpreter execution of
  top-level module-mode objects and methods.
- `REIMPLEMENT` and base-mode calls (`Base!Proc(...)`) in the interpreter.
- `RANGE(low:high)` typing, interpreter checks, and C backend storage/result checks.
- Stable object identities for region/event/lock handling.
- Region object state commit/reload and lock release around cooperative `DELAY`.
- Shared reference and event storage across process forks.

### Changed

- Structure literals are supported in field order.
- Inherited nested mode components are addressable through derived mode paths.
- `DO FOR EVER` and procedure-definition semicolon requirements are documented and
  tested against Z.200.

### Known limitations

- LLVM does not yet support text, exceptions, sets/powersets, module/package linking,
  moreta object modes, generics, or concurrency.
- C backend remains the default native backend and intentionally stops before
  moreta and concurrency.
- The C backend does not check range-valued procedure arguments.
- The infinite example-32 producer/consumer workload still exposes a region
  scheduling/state issue when both region programs run concurrently.

## 0.1.0

- Initial interpreter and C backend for the sequential/static subset.
- Packages, manifests, multi-file builds, grant files, and dependency linking.
- Parser/sema/run fixtures and native conformance gate.
