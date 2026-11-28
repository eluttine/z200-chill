# TODO

This file tracks remaining work and the boundary between the portable C backend and the
future LLVM backend. Keep items small, testable, and ordered by risk.

## Status snapshot

- The interpreter is the reference implementation for the supported subset.
- `z200c compile` provides a portable C11 backend for a broad sequential/static subset.
- Native tests cover language structure, runtime failures, text/files, grants, and
  reference-count cleanup.
- Native ownership is reference-counted and unwind-safe for normal scopes, loops,
  labelled exits, and caught exceptions.
- Full native concurrency, generics, moreta, and optimized code generation are not C
  backend goals.
- The current platform target is Linux only. Windows and macOS support are out of scope
  until explicitly revisited.

Verification gate before any commit:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

## 1. Finish the C backend's meaningful language scope

These items are worth doing in the C backend because they complete the sequential/static
subset and exercise the same typed information the LLVM backend will need.

- [ ] Add dynamic multidimensional slice bounds.
  Start in the checker/interpreter type model; the C backend should follow the shared
  representation rather than invent a native-only shape.
- [ ] Add wide text/bit-string execution only if the C backend must pass broad
  interpreter fixtures. Otherwise leave `WCHAR`/`WTEXT` and `BOOLS` execution to LLVM.
- [ ] Native module linking for grant-file-only dependencies without source metadata.
- [x] Extract the generated runtime helpers into `runtime/z200rt.h`:
  - refcounted payload allocation,
  - string/powerset/text operations,
  - cleanup stack and exception frames,
  - association/access file records,
  - text formatting helpers.
- [x] Split `runtime/z200rt.h` into a public header plus `runtime/z200rt.c`, compiled
      as a separate translation unit with exported signatures for LLVM reuse.
- [x] Package the native runtime as a static archive (`libz200rt.a`).
- [x] Reduce the exported runtime ABI to generated-code operations and replace direct
      global-state access with accessor functions.
- [ ] Freeze the exported runtime ABI and optionally add a shared-library form.
- [x] Parse, normalize, and register top-level `SYNMODE`/`NEWMODE` program units;
      the interpreter executes top-level module-mode objects and methods.
- [x] Parse `SYN` declarations, evaluate integer constant synonyms in expressions and
      static array/`RANGE` bounds, and lower them as literals in all backends.
- [x] Implement `RANGE(low:high)` typing and interpreter runtime bounds checks.
- [x] Implement structure literals in field order across the checker, interpreter,
      C backend, and LLVM backend.
- [x] Add C backend runtime bounds checks for variable, field, initializer, and
      procedure-result storage.
- [ ] Add C backend range-valued procedure argument checks.
- [ ] Add LLVM `RANGE` runtime checks and range-valued procedure boundary checks.
- [x] Implement `REIMPLEMENT` dispatch and base-mode `Base!Proc(...)` calls in the
      interpreter, including inherited procedure lookup and state propagation.
- [ ] Implement `REIMPLEMENT`/base-mode dispatch in the C and LLVM backends.
- [ ] Implement non-integer `SYN` constants.
- [x] Normalize and pair top-level module/region mode SPEC/BODY units, register them in
      a program-global mode scope, and accept `SEIZE` of globally visible modes in the
      checker.
- [x] Execute top-level module-mode objects, state initializers, and method dispatch in
      the interpreter, including inherited modes.
- [ ] Implement top-level mode objects and method dispatch in the C and LLVM backends.

## 2. C backend stop line

The C backend should **not** grow into the following. These belong to the LLVM/full-native
track:

- processes, signals, timers, buffers, regions, tasks, and schedulers,
- task/region moreta object execution,
- moreta lifecycle, inheritance, and component dispatch,
- generic procedure/module/region/process lowering,
- preemptive or coroutine-based concurrency,
- sophisticated optimization, debug info, and source maps,
- full cross-package ABI and piecewise linking,
- a second full implementation of dynamic-shape or sub-location semantics just for C.

The C backend remains a bootstrap/fallback target for the sequential/static subset. The
interpreter remains authoritative for semantics not implemented natively.

## 3. LLVM handoff criteria

Start the LLVM backend when these are true, rather than waiting for every C feature:

1. **Typed IR is the lowering input**
   - Sequential declarations, expressions, calls, aggregates, text, references,
     exceptions, and module symbols are represented in typed IR.
   - The LLVM backend does not duplicate the C backend's AST-walking logic.

2. **Runtime ABI is defined**
   - Value layout for scalars, strings, text records, powersets, structures, arrays,
     references, associations, and access locations.
   - Parameter passing (`IN`, `OUT`, `INOUT`, `LOC`) and array/result wrappers.
   - Refcount retain/release/copy/drop and unwind cleanup entry points.
   - Exception raise/handler ABI and handler cleanup markers.
   - Module symbol/visibility conventions for `GRANT`/`SEIZE`.

3. **C backend scope is frozen**
   - Text sub-locations and dynamic slices are either implemented or explicitly
     declared unsupported in both native backends.
   - No active semantic changes are pending only in the C code generator.

4. **Conformance gate**
   - `tests/native_run_ok.txt` lists the sequential fixtures that must pass natively.
   - Native `run_fail` behavior is stable, including `live-payloads: 0` under
     `Z200C_RC_STATS=1`.
   - New sequential fixtures are added to the native gate when implemented.

5. **Diagnostics are stable**
   - Unsupported LLVM-first features are rejected with stable codes and clear messages.
   - The interpreter and native backends agree on mode errors and runtime checks.

## 4. LLVM roadmap after handoff

- [x] LLVM target skeleton using textual LLVM IR and `clang`.
- [x] Scalar modes, variables, expressions, calls, procedures, `IF`/`DO`, assertions,
      and simple output.
- [x] `CASE` with multiple selectors and typed labels.
- [x] LLVM scalar runtime ABI linkage for checked arithmetic, division/modulo, and
      assertion failures.
- [x] LLVM strings: assignment, concatenation, comparison, string arrays, and
      `READLINE`.
- [x] LLVM one- and multidimensional arrays with literals, indexing, copying, and
      bounds checks.
- [x] LLVM named structures, nested fields, structure parameters/results, and arrays of
      structures.
- [x] LLVM constant-bound one- and multidimensional array slices and slice
      assignment, including string and structure elements.
- [x] LLVM references: address-of, dereference reads/writes, field/index selection
      through references, `NULL` comparison, null checks, and `REF` parameters/results.
- [x] LLVM string ownership cleanup for locals, temporaries, string arrays, procedure
      results, module globals, labelled exits, and loop exits.
- [x] LLVM structure-field string ownership for field, whole-structure, and element
      assignment, scope cleanup, array elements, and references.
- [x] LLVM dynamic one-dimensional slices: runtime bounds and length checks,
      dynamic slice assignment targets, slice/array equality, and slices passed as
      array arguments.
- [x] LLVM array results through a caller-provided result buffer, and array literals
      as procedure arguments.
- [x] LLVM structure parameters and results with owned string fields.
- [x] LLVM `OUT`, `INOUT`, and `LOC` parameter passing for scalar, string,
      structure, and array modes.
- [x] LLVM structure equality and arrays of structures with owned string fields,
      including local/global cleanup and slice equality.
- [ ] LLVM exception-frame integration.
- [ ] Arrays, slices, structures, strings, powersets, text.
- [ ] Module linking, grants, and package ABI.
- [ ] Exception frames and runtime range/overflow checks.
- [ ] Moreta object layout, constructors/destructors, methods, and visibility.
- [ ] Generic instantiation/lowering.
- [ ] Cooperative processes, signals, buffers, timers, regions, and tasks.
- [ ] Optimization, debug info, and source maps.

## 5. Interpreter and conformance backlog

The interpreter remains the reference while native work proceeds.

- [ ] Full coroutine-based main-process termination semantics.
- [ ] Scheduler: starting a process that immediately delays must not prevent the main
      process from starting later processes before deadlock is reported.
- [ ] Release region/object locks and commit/reload object state around cooperative
      `DELAY` inside region-mode procedures.
- [ ] Arrays of references, nested references, and remaining reference-to-sub-location
      cases that are still deferred.
- [ ] Moreta task/region object modes and generic region/process templates.
- [ ] Keep `tests/run_ok`, `tests/run_fail`, and `tests/sema_fail` growing with every
      language change.
- [ ] Add native fixture mirrors for new sequential features where practical.

## 6. Tooling and documentation

- [ ] Update `docs/decisions.md` §10.9: code generation is no longer future work; record
      the C bootstrap scope and LLVM handoff policy.
- [ ] Keep `docs/backend.md` as the current C-backend contract and limitation list.
- [ ] Document the runtime payload/cleanup/exception ABI before LLVM lowering starts.
- [ ] Decide and test an MSRV, or document stable-only policy.
- [ ] Add a stable/nightly CI matrix when there is a concrete reason.
- [ ] Add native runtime allocation/ownership stress tests to CI.

## 7. Completed milestones (summary)

The following areas are implemented and no longer need backlog entries:

- shared reach/grant model and virtual-grant normalization,
- conformance fixtures and diagnostic-code assertions,
- cooperative interpreter concurrency, moreta objects, generics, associations, and text,
- C backend sequential/static coverage:
  - variables, control flow, procedures and parameters,
  - arrays, multidimensional arrays, slices, structures, association arrays,
  - strings, floats, powersets, references,
  - text/access sub-location references, aliased text record cells, and dereferenced
    transfer locations,
  - text formatting, text files, associations, and access records,
  - exceptions, runtime checks, and integer width enforcement,
  - cross-module grants and seized modes,
  - reference-counted string/powerset/text payloads,
  - unwind-safe cleanup for scopes, loops, labelled exits, and caught exceptions,
  - configurable C compiler selection and CRLF-safe `READLINE`.
