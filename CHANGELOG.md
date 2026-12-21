# Changelog

## Unreleased

### Added

- Full timeoutable process model in interpreter and LLVM runtime: per-process
  nested time-supervision stacks with earliest-expiry selection and handler id
  matching, cooperative `WAIT`/`EXPIRED`, `AFTER ... DELAY` pending supervision
  activation, timeout handling across delay/receive/buffer-send/region waits, and
  `CYCLE` timeout checks.
- Cross-package Moreta metadata in grant files: `BASED_ON` bases, `IMPLEMENTS`
  links, abstract/final/assignable flags, component visibility, and interface
  procedure flags survive grant generation/import for downstream inheritance and
  interface checks.

## 1.17.0

Release focus: **LLVM action completeness and conformance**.

### Added

- Scheduler fairness/priority guarantees in interpreter and LLVM runtime: FIFO
  round-robin ready queues, task workers yielding between jobs, highest-priority
  event/buffer/signal selection with FIFO ties across `RECEIVE CASE` alternatives,
  delayed buffer-sender priority promotion, and `PRIORITY` on task component
  procedure calls.
- Moreta visibility/interface rules: spec-granted public components, internal
  spec components, body-only private components, inherited internal access with
  private hiding (fields, methods, mode aliases), `INCOMPLETE` interface
  signatures, `REIMPLEMENT`/`FINAL` validation, abstract/assignable/final
  consistency, public assertion procedures, base-mode call visibility checks,
  structural mode-component matching, and grant-file component visibility/
  procedure-attribute preservation.
- Generalized `ACCESS` record modes beyond narrow/wide character lines:
  scalar/range, `FLOAT`, `BOOL`, `CHAR`/`WCHAR`, `BOOLS`, sets/powersets,
  references/rows, NULL-only `PTR`, assignable module modes, fixed structures,
  and fixed array/multidimensional-array records in interpreter and LLVM,
  including composite records with string/bit-string/reference/powerset/nested
  fields, arrays of strings or structures, and explicit variable-length
  `DYNAMIC` records, with sequential/indexed `READRECORD`/`WRITERECORD` and
  `TEXT` line compatibility.
- Main module body now executes as a cooperative scheduler coroutine in the
  interpreter and LLVM runtime, with scheduler-managed delays, receive waits,
  timers, `STOP` termination, and action-boundary interleaving.
- Full structure tuple semantics in interpreter and LLVM: `.field`-labelled
  tuples, grouped equivalent fields, tagged variant tuples with literal tag
  validation and active-field checking, and tag-less variant tuple
  alternative selection.
- Runtime `THIS_FAIL` for `THIS` evaluated outside a process or in a task
  location, in interpreter and LLVM.
- Association/file model completion: explicit association attributes, `MODIFY`
  attribute mutation parameters, `CONNECT` attribute and usage checks,
  implicit disconnection on reconnect/dissociate, and sequential `WRITEONLY`
  truncation in interpreter and LLVM.
- Runtime-parameterized array and string mode arguments for `SIZE`, `UPPER`,
  `LOWER`, and `LENGTH` in interpreter and LLVM, with runtime `RANGEFAIL`
  checks, including unbounded `CHARS`/`WCHARS`/`BOOLS` string-mode origins.
- Tagged and tag-less variant structure modes and parameterized structure mode
  arguments for `SIZE`, with worst-case static layout, runtime `TAGFAIL` when
  no alternative matches, and tag-checked runtime variant field
  access/assignment for tagged variants.
- LLVM multiple assignment for aggregate array and record targets.
- LLVM `GOTO` out of nested cleanup scopes: `BEGIN`, labelled actions, loops,
  timing actions, and handled blocks now unwind their cleanup, handlers, and
  deadlines before branching.

### Fixed

- LLVM statement-list cleanup marks around labelled actions no longer break
  dominance for jumps into a label.

### Known limitations

- The cooperative scheduler remains single-threaded and does not provide OS-thread
  parallelism or full timeoutable-process semantics.
- Moreta dispatch remains static by declared mode, and grant schema 1 does not
  serialize cross-package `BASED_ON`/abstract/final/assignable metadata.
- Generalized record modes exclude variant-structure, dynamic parameterized,
  non-null `PTR`, abstract/non-assignable moreta, and non-value fields.
- Nested `REF`/`ROW` modes, full storage-lifetime semantics, and full piecewise
  remote execution remain outside the documented subset.
- The C backend remains a frozen maintenance-only sequential fallback.

## 1.16.0

Release focus: **C backend freeze and remaining action syntax**.

### Added

- C backend support for `SIZE`, `UPPER`, `LOWER`, `EOLN`, and mode/string
  `LENGTH`.
- Remaining standard compound assignments: `OR:=`, `XOR:=`, `AND:=`, `MOD:=`,
  `REM:=`, and `**:=` (interpreter and LLVM).
- `PRE`/`POST` conditions on generic procedure templates.
- Multiple assignment (`a, b := value`) in interpreter and LLVM.
- `GOTO label` in interpreter and same-scope LLVM control flow.

### Changed

- C backend scope frozen as a maintenance-only sequential fallback; the supported
  subset gate in `tests/native_run_ok.txt` is expanded to 58 fixtures and documented
  in `docs/backend.md`.

### Known limitations

- LLVM `GOTO` across nested cleanup scopes is rejected; multiple-assignment
  aggregate array/record targets are interpreter-only.
- Association/file model remains simplified.
- Moreta visibility and scheduler guarantees remain partial.
- Runtime-parameterized mode arguments and unbounded string bounds remain
  unsupported.
- `TAGFAIL` and `THIS_FAIL` are not yet raised.

## 1.15.0

Release focus: complete predefined names, time supervision, and procedure
assertions.

### Added

- `EOLN(text)` predefined routine in interpreter and LLVM backend.
- Named and inline mode arguments for `SIZE`, `UPPER`, `LOWER`, and `LENGTH`.
- Appendix III predefined-name and exception-name inventory in
  `docs/z200-predefined.md`; all Appendix III.2 names are now implemented in
  interpreter and LLVM.
- `WAIT` and `EXPIRED` time-supervision routines; `TIMERFAIL` for `WAIT` without
  a supervision.
- `INTTIME` action decomposing TIME values into Gregorian components.
- Declared `TIME`/`DURATION` locations in the LLVM backend.
- Procedure `PRE`/`POST` conditions with `PREFAIL`/`POSTFAIL`.
- `MODIFY(association, params...)` accepts parameters and raises `MODIFYFAIL`.
- C backend support for `ABS`, `PRED`, `SUCC`, `NUM`, powerset `CARD`/`MAX`/`MIN`,
  string `LENGTH`, and floating-point math routines.

### Changed

- Storage failures now raise standard `ALLOCATEFAIL` / `SPACEFAIL`; LLVM
  `ALLOCATE` checks `calloc` failure.

### Known limitations

- `GOTO` is still not implemented.
- Association/file model remains simplified.
- Moreta visibility and scheduler guarantees remain partial.
- C-backend parity still lacks text/IO, locations, and the full predefined set.

## 1.14.0

Release focus: Z.200 conformance foundation.

### Added

- `benchmarks/array-search` for branch-heavy binary search.
- Full Z.200 clause conformance matrix in `docs/z200-conformance.md`.
- Compiler directive clauses (`<> ... <>`) are accepted and ignored.
- Predefined value routines `ABS`, `PRED`, `SUCC`, `NUM`, `CARD`, `MAX`, `MIN`,
  `LENGTH` for strings, text, events, and buffers, layout-based `SIZE` for
  representable modes, `UPPER`/`LOWER` for integers, floats, chars, strings,
  arrays, and indexed text, and the standard floating-point math routines.
- `scripts/check_fixtures.sh` for normal, debug, fail, external, and pipeline
  verification.

### Changed

- Consolidated the LLVM availability skip check in the CLI test suite behind a
  `skip_without_llvm!` macro.

### Known limitations

- Predefined routines still lack text/IO built-ins and mode-name arguments.
- `GOTO` is still not implemented.
- Text/IO, association/access, moreta visibility, and scheduler semantics
  remain the major Z.200 gaps.

## 1.13.0

Release focus: exception overhead and moreta debug layouts.

### Added

- `exception-handling` now has a C `setjmp`/`longjmp` reference for handler
  overhead comparison.
- DWARF structure types and members for moreta module, region, and task modes
  whose components are scalars or supported records.

### Changed

- LLVM exception handlers use `_setjmp` instead of `setjmp`, avoiding a signal-mask
  syscall per handled action. The exception benchmark improves from roughly 17x
  to roughly 1.5x C.

### Known limitations

- Moreta layouts with arrays, text, powersets, or other unsupported components
  fall back to an opaque type.

## 1.12.0

Release focus: DWARF arrays and runtime types.

### Added

- DWARF multidimensional array types with one subrange per dimension, for scalar
  and record elements.
- Byte sizes and member layouts for named runtime types (text, powerset,
  association, access, event, buffer, slice).
- `benchmarks/matrix-transpose` for strided multidimensional access.

### Changed

- Debug builds keep link-time optimization enabled; `Z200C_LLVM_LTO=0` still
  disables it.

### Known limitations

- Moreta debug types remain opaque and unsized.
- Runtime-type member names mirror the C runtime header, not CHILL source names.

## 1.11.0

Release focus: DWARF records and benchmark breadth.

### Added

- DWARF structure types and member offsets for records with scalar and nested
  record fields, covering local and module-level record variables.
- DWARF array types for single-dimension arrays of records.
- Named opaque DWARF types for text, powersets, associations, access, events,
  buffers, bits, slices, and moreta values.
- `benchmarks/array-copy` for array-to-array copies.
- `benchmarks/exception-handling` for raise/catch throughput (CHILL-only).

### Known limitations

- Opaque runtime types have no members or size yet.
- Multidimensional arrays are flattened and not described dimensionally.

## 1.10.0

Release focus: LLVM call overhead.

### Changed

- LLVM omits cleanup fences in functions that register no cleanups, and
  handler save/restore in functions that install no handler. Scalar-only
  procedures see substantially less per-call bookkeeping.
- Tail-recursive procedures can now be optimized into loops; the stack-overflow
  regression uses a non-tail recursion to keep testing stack growth.
- LLVM folds duplicate integer range checks on already-checked values.

### Known limitations

- Recursive procedure calls remain several times slower than C, mostly from
  mandatory overflow checks and per-statement source locations.

## 1.9.0

Release focus: diagnostics, benchmark tooling, and DWARF variables.

### Added

- DWARF `DILocalVariable` metadata for scalar local declarations.
- DWARF `DIGlobalVariableExpression` metadata for scalar module globals.
- DWARF metadata for scalar procedure/process/moreta parameters.
- DWARF array types for single-dimension scalar arrays (locals and globals).
- Opt-in `Z200C_STEP_REPORT=1` diagnostics when the process step bound is hit.
- `benchmarks/procedure-call` workload for recursive procedure calls.
- `benchmarks/record-update` workload for structure arrays and field access.
- `--format json` machine-readable benchmark output.
- Benchmark regression baselines (`--save-baseline`, `--baseline`,
  `--max-regression`).

### Changed

- LLVM deadlock diagnostics report blocked-process and receiver counts.
- Debug builds use full debug-info emission instead of line-tables-only.
- Debug builds disable LTO automatically.

### Known limitations

- DWARF does not yet describe records, text, powersets, or multidimensional
  arrays.
- Parameters are described as variables, without `DW_AT_location` argument
  indices.
- Benchmark baselines are host- and load-dependent.

## 1.8.0

Release focus: benchmark observability.

### Added

- Benchmark harness reports peak resident memory (`VmHWM`) for CHILL and C runs,
  alongside wall-clock time and the CHILL/C ratio.

### Fixed

- `array-sum` C reference reads its array through a `volatile` view so the
  optimizer cannot remove the stores; its memory and timing numbers were
  previously not comparable to CHILL.

### Known limitations

- Peak-RSS sampling relies on `/proc/<pid>/status` and is Linux-only.
- RSS is a high-water mark, not an allocation total.

## 1.7.0

### Added

- DWARF subprogram names derived from generated LLVM symbols
  (`module_0`, process, moreta, task, and procedure names).
- DWARF linkage names preserve LLVM symbol names.
- `readelf --debug-dump=info` coverage for debug subprogram names.
- CI benchmark-harness smoke test.

### Known limitations

- Debug metadata remains line-table oriented; no variable/type info.
- Runtime helper frames are not CHILL frames.

## 1.6.0

### Added

- Opt-in LLVM DWARF line-table metadata via `Z200C_LLVM_DEBUG=1`.
  - per-function `DISubprogram`,
  - `DILocation` entries from emitted source locations,
  - lexical-block file scopes,
  - `!dbg` attachments on generated instructions.
- `llvm_emits_debug_line_tables` regression.
- `docs/debug-info.md`.
- `benchmarks/float-loop` for floating-point arithmetic and branching.

### Known limitations

- Line tables only; no variable/type debug metadata.
- Generated function names are shared (`z200c`).
- Runtime helpers are not represented as CHILL call frames.

## 1.5.0

Release focus: benchmark coverage and LLVM performance.

### Added

- Benchmarks for:
  - text formatting,
  - moreta method dispatch,
  - allocation/deallocation,
  - concurrency pipeline throughput,
  - matrix multiplication,
  - input-driven array processing.
- Benchmark harness support for CHILL-only workloads and stdin input.
- Installation and runtime packaging documentation (`docs/install.md`).

### Changed

- LLVM builds enable link-time optimization by default. `Z200C_LLVM_LTO=0`
  disables it.
- Runtime helpers now inline in optimized builds, substantially improving checked
  arithmetic, bounds checks, allocation, matrix, and moreta benchmarks.

### Fixed

- LLVM hoists constant-size `alloca` instructions to function entry blocks,
  preventing stack growth in loops and fixing concurrency stack overflows.
- Added `llvm_hoists_loop_allocas` regression test.
- Added `llvm_lto_can_be_disabled` regression test.

### Known limitations

- Benchmarks remain microbenchmarks.
- LLVM DWARF/debug metadata remains future work.
- Deeper moreta visibility and richer file models remain post-1.0 extensions.

## 1.4.0

Release focus: multidimensional-array benchmark coverage.

### Added

- `benchmarks/matrix-multiply`:
  - reads matrix size from stdin,
  - CHILL LLVM implementation using multidimensional arrays,
  - equivalent C reference,
  - output verification.
- Benchmark suite now covers:
  - checked integer arithmetic,
  - input-driven array processing,
  - matrix multiplication.

### Known limitations

- Benchmark coverage is still small and microbenchmark-oriented.
- More text, allocation, object, and concurrency benchmarks are future work.
- LLVM DWARF/debug metadata and packaging work remain future work.

## 1.3.0

Release focus: input-driven array benchmark and comparison-harness improvements.

### Added

- `benchmarks/array-sum`:
  - reads the iteration count from stdin,
  - CHILL LLVM and equivalent C reference implementations,
  - checksum verified against the closed-form sum.
- `scripts/bench_compare.py` now feeds optional `input.txt` file content to both
  CHILL and C programs.

### Known limitations

- Benchmark coverage remains small: arithmetic and array-sum only.
- More numeric, text, allocation, object, and concurrency benchmarks are future
  work.
- LLVM DWARF/debug metadata and packaging work remain future work.

## 1.2.0

Release focus: benchmark suite and language-performance comparison.

### Added

- `benchmarks/arithmetic`:
  - CHILL LLVM implementation,
  - equivalent C reference,
  - checksum verification.
- `scripts/bench_compare.py`:
  - builds the release compiler,
  - compiles each CHILL benchmark and C reference,
  - verifies identical output,
  - reports median times and the CHILL/C ratio.
- Benchmark guidance in `benchmarks/README.md`.
- Performance documentation for the comparison harness.

### Known limitations

- Only the arithmetic benchmark family is present so far.
- Additional numeric, text, allocation, object, and concurrency benchmarks are
  future work.
- LLVM DWARF/debug metadata and packaging work remain future work.

## 1.1.0

Release focus: post-1.0 developer experience and automation.

### Added

- `scripts/bench.sh`:
  - builds the release compiler,
  - benchmarks `examples/pipeline` compile/run at `-O0` and `-O2`,
  - optionally benchmarks the external finite concurrency example.
- Performance documentation now points to the benchmark script.

### Known limitations

- LLVM debug/DWARF source metadata remains future work.
- Package/installation documentation remains future work.
- Deeper moreta visibility and richer file models remain post-1.0 extensions.

## 1.0.3

### Fixed

- `compiles_native_procedures_example` now selects `--backend=c` explicitly instead
  of relying on a stale C-backend artifact from the old default.
- Verified the CLI suite from a clean state with `examples/*/target` removed.

## 1.0.2

### Fixed

- CI now installs `clang`, ensuring LLVM-backed tests are not silently skipped.
- CI runs default LLVM, explicit C fallback, and interpreter smoke commands.
- Replaced the stale pre-LLVM `TODO.md` roadmap with a post-1.0 plan.

## 1.0.1

### Fixed

- Updated README release/version text for 1.0.
- Removed stale "preview" wording from current documentation.
- Documented that LLVM is the default native backend and C is the explicit
  `--backend=c` fallback.

## 1.0.0

Release focus: **stable supported-subset release**.

### Breaking changes

- `z200c compile` now defaults to the **LLVM backend**.
  - Use `--backend=c` for the portable sequential C backend.
  - `--backend=llvm` and `--llvm` remain explicit LLVM selectors.
- Grant-file schema reset from 4 to **1** and frozen for 1.0.
  - Pre-1.0 grant files are not migrated.
  - Future breaking format changes increment the schema number.

### Added

- `docs/conformance.md` as the supported-subset conformance statement.
- Frozen 1.0 policies for:
  - grant-file schema,
  - LLVM runtime ABI,
  - default backend,
  - moreta visibility scope,
  - association/file-model scope.
- Performance baseline and regression policy.
- Default-backend regression test.

### Stable guarantees

- Interpreter remains the semantic reference.
- LLVM is the default native backend.
- C remains supported as `--backend=c`.
- The LLVM runtime ABI is frozen at generation 1 for the package-local runtime model.
- The grant-file format is frozen at schema 1.
- Supported-subset conformance is defined by `docs/conformance.md` and the fixture
  gate.

### Known limitations

- The project does not claim full Z.200 conformance or GNU CHILL compatibility.
- Moreta visibility/interface support is limited to the documented model.
- Association/file handling is the documented line-record model.
- Scheduler fairness/priority guarantees and coroutine main-process execution remain
  outside the 1.0 scope.
- Further optimizer/performance work remains future work.

## 0.15.0

Release focus: 1.0 readiness and conformance boundary.

### Added

- `docs/conformance.md` defining the supported-subset conformance statement.
- Grant-file schema freeze policy:
  - schema numbers are independent of compiler versions,
  - `0.x` may break freely,
  - the format is renumbered to schema 1 at the 1.0 freeze.
- LLVM runtime ABI policy:
  - internal during `0.x`,
  - package-local runtime remains the 1.0 deployment model,
  - ABI generation 1 freezes at 1.0.
- Default-backend policy:
  - C remains default during `0.x`,
  - LLVM becomes default at 1.0,
  - `--backend=c` remains the portable fallback.
- Frozen 1.0 scope for:
  - moreta visibility/interface rules,
  - association/file models.
- Performance baseline and regression policy.
- README links to the conformance and backend policies.

### Known limitations

- Implementation of the frozen 1.0 scope still has remaining edge cases.
- C backend remains sequential and default during 0.x.
- LLVM runtime ABI remains internal until 1.0.
- No hard performance thresholds are enforced yet.

## 0.14.0

Release focus: moreta interface mode matching.

### Added

- Interface mode components are matched by name and structural equivalence instead
  of exact `ModeId`.
- Structural comparison covers structure fields and arrays recursively.
- `interface_mode_components.ch` covers implementation-local nested structure modes.
- `sema_fail/interface_mode_component_mismatch.ch` rejects incompatible field shapes.

### Known limitations

- Deeper moreta visibility/interface validation.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains the default sequential backend.
- The LLVM runtime ABI remains internal.

## 0.13.0

Release focus: association and file-model hardening.

### Fixed

- `READABLE` and `WRITEABLE` association attributes now check host-file read/write
  access instead of merely reporting file existence.
- Added interpreter and LLVM regression coverage for a readable, non-writable
  association.

### Known limitations

- Deeper moreta interface/visibility validation.
- Complete association/file models beyond the simplified line-record model.
- Further optimizer/performance coverage.
- C backend remains the default sequential backend.
- The LLVM runtime ABI remains internal.

## 0.12.0

Release focus: moreta and association conformance expansion.

### Added

- `interface_multiple_inheritance.ch`:
  - `INTERFACE I3 BASED_ON I1, I2`,
  - spec/body module implementing `I3`,
  - inherited components from both bases required by `IMPLEMENTS`.
- `association_attributes.ch`:
  - `EXISTING`, `READABLE`, `WRITEABLE`, `INDEXABLE`, `SEQUENCIBLE`, `VARIABLE`,
  - parameterless `MODIFY`,
  - dissociation/re-association behavior.

### Changed

- `docs/moreta.md` documents multiple interface bases in `IMPLEMENTS` matching.

### Known limitations

- Deeper moreta interface/visibility validation.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains the default sequential backend.
- The LLVM runtime ABI remains internal.

## 0.11.0

Release focus: moreta interface conformance coverage.

### Added

- `interface_inheritance_chain.ch` covering:
  - `INTERFACE I2 BASED_ON I1`,
  - `IMPLEMENTS I2` in a spec/body module,
  - inherited interface components required by implementation matching.

### Changed

- `docs/moreta.md` now documents inherited interface matching through `BASED_ON`.

### Known limitations

- Deeper moreta visibility/interface validation beyond exact component matching.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains the default sequential backend.
- The LLVM runtime ABI remains internal.

## 0.10.0

Release focus: runtime robustness and diagnostics.

### Added

- Process stacks now use `mmap` with a protected guard page.
- `SIGSEGV`/`SIGBUS` handling on an alternate signal stack reports:
  - `STACKOVERFLOW: process stack overflow` for guard-page faults,
  - `SIGNAL: segmentation fault` for other fatal faults.
- Stack-overflow regression coverage with `Z200C_PROCESS_STACK=16384`.

### Known limitations

- Deeper moreta interface inheritance/visibility validation.
- Complete association/file models.
- Further optimizer/performance coverage.
- C backend remains the default sequential backend.
- The LLVM runtime ABI remains internal.

## 0.9.0

Release focus: observability and developer experience.

### Added

- Source locations in LLVM runtime failures.
  - Statements emit `z_set_location(file, line, column)`.
  - `z_fail` and unhandled-exception output include `file:line:column` when a
    location is set.
  - Added source-location regression coverage.
- Optimizer smoke coverage for `Z200C_LLVM_OPT=-O0` and `-O2`.

### Known limitations

- Process stack-overflow diagnostics.
- Deeper moreta interface inheritance/visibility validation.
- Complete association/file models.
- C backend remains the default sequential backend.
- The LLVM runtime ABI remains internal.

## 0.8.0

Release focus: semantic completeness and diagnostics hardening.

### Added

- Per-field `Undefined` tracking for local structures.
  - Runtime defined flags per leaf field path.
  - Nested field paths.
  - Field assignment defines only the assigned path and descendants.
  - Whole-structure assignment defines all leaf paths.
- Runtime defined flags for module-global structure fields.
  - Def-use ordering is enforced: reading before assignment fails even if the
    field is assigned later.
  - Address-taking marks the referenced field/path defined to avoid false
    positives from reference-based writes.
- New `run_fail` fixtures:
  - `partial_struct_undefined.ch`
  - `global_partial_struct_undefined.ch`
  - `global_struct_order.ch`

### Known limitations

- Deeper moreta interface inheritance/visibility validation.
- Complete association/file models.
- LLVM debug/source-location metadata.
- C backend remains the default sequential backend.
- The LLVM runtime ABI remains internal.

## 0.7.0

Release focus: semantic hardening after backend maturity.

### Added

- Arbitrary-length LLVM bit strings.
  - Bit strings are represented as refcounted byte strings of `0`/`1` characters.
  - Removed the previous 512-bit limit.
  - Added 600-bit regression coverage for `NOT`, `AND`, `OR`, `XOR`,
    concatenation, and ordering.
- Local `Undefined` tracking in LLVM.
  - Uninitialized local scalar, range, bit-string, and structure values carry a
    runtime defined flag.
  - Reads fail with `UNDEFINED: undefined value`.
  - Structure roots become defined after the first field assignment.
  - Added `run_fail/local_undefined.ch`.

### Known limitations

- Per-field `Undefined` tracking inside partially initialized structures remains
  future work.
- Deeper moreta visibility/interface rules and complete association/file models
  remain deferred.
- C backend remains the default sequential backend.
- The LLVM runtime ABI remains internal to this compiler/runtime pair.

## 0.6.0

Release focus: backend maturity, explicit backend selection, and runtime ABI
stabilization.

### Added

- CLI backend selection:
  - `z200c compile --backend=c`
  - `z200c compile --backend=llvm`
  - `--llvm` remains a compatibility alias.
- Manifest backend selection with `[build] backend = "c" | "llvm"`.
- LLVM runtime ABI version `1`, exposed through `z_runtime_abi_version()`.
- Generated LLVM programs check the runtime ABI at startup.
- Backend matrix regression covering a shared C/LLVM language subset.
- Missing-`clang` diagnostic coverage via `Z200C_LLVM_CC`.
- `docs/runtime-abi.md`.

### Changed

- Refreshed `docs/subset.md`, `README.md`, `docs/manifest.md`, `docs/backend.md`,
  and `docs/llvm.md` for current backend status.
- Documented runtime ABI packaging/linking expectations.

### Known limitations

- The C backend remains the default native backend and intentionally stops before
  moreta and concurrency.
- LLVM bit strings are limited to 512 bits.
- `Undefined` tracking remains conservative for locals and partial structures.
- The LLVM runtime ABI is internal to this compiler/runtime pair.

## 0.5.0

Release focus: structural refactoring and semantic hardening. No new
user-facing language surface is introduced in this release.

### Refactored

- LLVM backend split into focused modules:
  `types`, `declarations`, `expr`, `stmt`, and `moreta`.
- Interpreter expression and statement evaluation split into `interp/expr` and
  `interp/stmt`.
- Shared `StmtVisitor` / `walk_stmts` traversal in the IR.
- LLVM runtime declarations centralized in one constant.
- `Local`/`Global` constructors replace ad-hoc construction.
- LLVM ownership classification unified between declarations and codegen.
- Runtime source grouped into explicit sections.
- Reusable `Package` helpers in CLI tests; newer LLVM tests migrated.

### Hardened

- `OUT` parameters require definite assignment along all branches.
- Main-process `STOP` semantics match between interpreter and LLVM backend.
- Interpreter region/task lock waits now honor enclosing timeouts and run
  `TIMEOUT` actions, matching the LLVM backend.
- Added `main_process_stop.ch` and `region_call_timeout.ch` fixtures.

### Known limitations

- C backend remains the default native backend and intentionally stops before
  moreta and concurrency.
- LLVM bit strings longer than 512 bits are rejected.
- `Undefined` tracking remains conservative for locals and partial structures.
- The LLVM runtime ABI is internal to this compiler/runtime pair.

## 0.4.0

Release focus: hardening the LLVM concurrency preview and closing semantic gaps
left after 0.3.

### Added

- Persistent task workers: one long-lived worker process per task object, FIFO
  jobs, serialized direct access, idle queue blocking, and worker reaping.
- `TERMINATE` and scope-exit task shutdown with queued-job cancellation.
- Region/task lock waits honor `AFTER`/`AT` timeouts and run enclosing `TIMEOUT`
  actions.
- Main-process `STOP` terminates the program, abandons queued work, and skips the
  shutdown deadlock check.
- `WTEXT(n)` support with UTF-8 code-point-aware assignment, reading, writing,
  padding, editing/IO, and text indices.
- Bit strings up to 512 bits, including multiword `NOT`/`AND`/`OR`/`XOR`,
  concatenation, equality, and ordering.
- Arrays of references, `ROW`, untyped `PTR`, and module-mode objects.
- Integer exponentiation (`**`) with runtime `OVERFLOW` checks.
- Nested body modules and process `LOC` parameters.
- Runtime checks for fixed/varying `CHARS`, `WCHARS`, `BOOLS`, `TEXT`, and
  `WTEXT` lengths.
- Undefined-read detection for never-written module structure variables.
- Regression coverage for runtime diagnostics, bounded modes, region timeouts,
  task termination, and UTF-8 text.

### Fixed

- Region/task event and buffer components are aliased to object storage so waits
  remain visible across method calls and `DELAY`.
- LLVM shutdown reports deadlocks for all blocked waiter types.
- Scheduler yields align with the interpreter for `DO WHILE`/`DO FOR` and
  consecutive `START` statements.
- Struct types referenced only by checked method locals or inherited nested
  modes are emitted.
- Handled `BEGIN` block declarations are visible to handler actions.
- `TERMINATE` on module/task objects without destructors uses the drop function.
- Runtime diagnostics for array slices, record indices, text/access modes, float
  division by zero, `TERMINATE(NULL)`, unassigned `OUT` parameters, and
  unhandled exceptions match the interpreter.

### Known limitations

- The C backend remains the default native backend and intentionally stops before
  moreta and concurrency.
- LLVM bit strings longer than 512 bits are rejected.
- Undefined tracking is conservative and covers never-written module structure
  variables rather than full dataflow.
- Unassigned `OUT` checking is conservative: it rejects parameters with no
  assignment anywhere in the body.
- Interpreter-side region timeout supervision and main-process termination remain
  deferred; the LLVM backend implements both.
- The LLVM runtime ABI is internal to this compiler/runtime pair.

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
