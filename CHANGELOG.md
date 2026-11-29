# Changelog

## Unreleased - 0.2.0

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
