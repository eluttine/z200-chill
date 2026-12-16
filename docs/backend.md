# Native C Backend

`z200c compile --backend=c [path]` emits C and uses the system C compiler to
produce a native executable in `target/z200c/<package>`. As of 1.0 the default
`z200c compile [path]` selects LLVM; `--backend=c` selects this sequential fallback.

The interpreter remains the reference implementation. The native backend deliberately
accepts only a small, deterministic subset and reports a clear diagnostic for anything
else. `tests/native_run_ok.txt` is the native conformance gate: every listed
interpreter fixture must compile, run, and report zero live payloads through the C
backend.

## Support freeze (1.16)

As of 1.16 the C backend is **frozen as a maintenance-only sequential fallback**:

- The supported subset is exactly the fixtures listed in `tests/native_run_ok.txt`
  (58 fixtures at the freeze point), plus what the compiler accepts within the same
  documented sequential feature set.
- The gate is the `native_run_ok_fixture_gate` test, which runs as part of
  `cargo test --all`. It compiles each listed fixture with `--backend=c`, runs it with
  `Z200C_RC_STATS=1`, and requires zero live payloads.
- New language features and predefined routines target the interpreter and LLVM
  backend. The C backend receives only bug fixes, portability fixes, and compatibility
  updates forced by shared frontend/runtime changes.
- Unsupported constructs must continue to fail with an explicit diagnostic instead of
  falling back silently.
- The C backend is not a conformance target. The interpreter and LLVM backend are.
- Revisit at 2.0: if no user depends on `--backend=c`, deprecate one release ahead and
  remove it in 2.0.

Adding a fixture to `tests/native_run_ok.txt` is a scope change, not routine test
maintenance; do it only when intentionally expanding the frozen subset.

## Backend strategy

This project uses a two-tier native strategy:

- **C backend** — a portable bootstrap/fallback backend aimed at a broad
  sequential/static subset: procedures, arrays, text, references, exceptions, runtime
  checks, and module linking.
- **LLVM backend** — the eventual full-native target for optimized code, a dedicated
  CHILL runtime ABI, moreta lowering, and concurrency.

The C backend is not intended to become the sole full-language backend. Full CHILL
concurrency is unlikely to be implemented in generated C. The interpreter remains the
reference implementation for the complete supported language.

## Current native subset

- one or more non-spec modules, including `SEIZE`/`GRANT` access to variables,
  procedures, named modes, and their set-element constants from other modules and
  source package dependencies; seized modes work in arrays and nested structure
  definitions, and module order does not matter,
- `DCL` variables of integer, floating-point, boolean, character, and character-string
  modes,
- initializers,
- assignments to simple variables,
- integer/boolean arithmetic, comparisons, and logical operators,
- `FLOAT` literals, arithmetic/comparisons, conversion, arrays, structure fields,
  parameters/results, and `%C`/`%F` text formatting and reading,
- character-string equality, inequality, ordering comparisons, concatenation, and
  `//:=` concatenation assignment,
- named set modes and set-element constants,
- powersets over integer, character, and boolean members, with literals and ranges,
  `IN`, union/difference/intersection, equality, subset ordering, structure fields,
  procedure parameters/results, and arrays of powersets,
- named structure modes with scalar/string or nested structure fields, field access,
  field assignment, whole-structure assignment, structure equality, and references to
  scalar fields,
- `READLINE` input,
- `REF` modes including scalar variables, structure fields, whole structures, whole
  arrays, multidimensional arrays, and array elements; `NULL`, reference comparison,
  dereference reads and assignment, field access through structure references, indexed
  dereferences, and passing dereferenced arrays to array parameters,
- `ASSERT`,
- `IF` / `ELSE IF` / `ELSE`,
- `BEGIN` blocks with scoped local declarations and shadowing,
- `CASE` with one or more selectors, typed labels, ranges, `(ELSE)`, `(*)`, and
  unparenthesized `ELSE` alternatives,
- `DO WHILE`, `DO FOR`, `DO FOR EVER`, labelled actions/blocks, and labelled or
  unlabelled `EXIT`,
- procedures with `IN`, `OUT`, `INOUT`, and `LOC` scalar and array parameters,
  including multidimensional arrays, arrays of structures, and array literals passed
  directly to `IN` parameters, plus scalar and array results (including arrays of
  structures),
- procedure calls, `RETURN`, and `RESULT`,
- integer conversions in the generated C representation,
- scalar, structure, powerset, and association arrays of up to four dimensions with
  indexing, element assignment, nested initializers, array-literal assignment,
  same-mode array copying, and same-mode equality where the element mode supports it,
- one-dimensional array slices with constant or runtime bounds, `UP` sizes, slice
  reads, slice assignment, slice arguments, and slice equality. Runtime slices carry a
  data pointer and element count and check length when converted to fixed array modes,
- constant-bound multidimensional slices, including strided reads, slice assignment,
  slice arguments, and slice equality. Materialized multidimensional slices use
  row-major temporary arrays,
- narrow sequential `TEXT(n)` records, including assignment, equality, direct
  procedure parameters, and structure fields,
- `SETTEXTINDEX` / `GETTEXTINDEX`,
- disconnected `WRITETEXT` / `READTEXT` on narrow sequential `TEXT(n)` and varying
  `CHARS`/`CHARS(n)` locations, with literal text, conversions, fixed and variable
  widths, left alignment, padding, overflow markers, editing clauses (`X`, `>`, `<`,
  `T`), and io-control clauses (`%/`, `%+`, `%-`, `%?`, `%!`, `%=`). Writes support
  `%C`, `%B`, `%O`, and `%H` for `INT`, `BOOL`, `CHAR`, and strings. Reads support
  `%C`, `%B`, `%O`, and `%H` for `INT`, `BOOL`, `CHAR`, and strings, including widths
  and variable widths. Explicit text indices, bounded-string length checks, and
  `TEXTFAIL` checks are supported,
- `ASSOCIATION` values and narrow `ACCESS` locations over line-record files, including
  `ASSOCIATE`, `DISSOCIATE`, `ISASSOCIATED`, `CREATE`, `DELETE`, `MODIFY`, `CONNECT`,
  `DISCONNECT`, `GETUSAGE`, `OUTOFFILE`, `READRECORD`, `WRITERECORD`, and the
  `EXISTING`/`READABLE`/`WRITEABLE`/`INDEXABLE`/`SEQUENCIBLE`/`VARIABLE` attributes,
- connected narrow `TEXT(n)` locations, including indexed text modes, file-backed
  `WRITETEXT`/`READTEXT`, sequential and indexed records, and usage restrictions,
- text sub-location references: `GETTEXTACCESS`, `SETTEXTACCESS`, `GETTEXTRECORD`,
  `SETTEXTRECORD`, and `GETASSOCIATION`, including aliased bounded varying string
  record cells and dereferenced text/access references as transfer locations,
- `WRITE` and `WRITELINE` with one value argument,
- runtime checks for array bounds, division/modulo by zero, signed overflow in
  `+`/`-`/`*`/unary `-`, and `NULL` dereference,
- signed range checks for `SHORT_INT`, `INT`, and `LONG_INT` on literals, assignments,
  initializers, conversions, procedure results, array elements, and arithmetic. Values
  still use an `int64_t` C representation, with the default 16/32/64 width profile,
- `CAUSE` and `ON` handlers on module, procedure, and action bodies, including
  catching `ASSERTFAIL`, `RANGEFAIL`, and `OVERFLOW`.

Generated code is C11 with `int64_t` integers, `int` booleans/characters, and
`const char *` strings. Structure equality is generated field by field rather than with
`memcmp`, avoiding dependence on C padding/layout.

The current target platform is Linux. The C compiler is selected from `Z200C_CC`, then
`CC`, and defaults to `cc`. Windows and macOS support are out of scope for now.

## Not supported yet

- generics,
- moreta modes and objects,
- arrays of more complex composite element modes,
- structure initializers and structure literals,
- references to array slices, text, and buffers,
- dynamic multidimensional slice bounds and slice-valued references,
- wide or array-valued text modes; `GETASSOCIATION` reference results; text
  sub-location references (`GETTEXTACCESS`, `SETTEXTACCESS`, `GETTEXTRECORD`,
  `SETTEXTRECORD`); scientific floating-point text conversions,
- exception propagation across separate packages,
- processes, regions, tasks, signals, and timing,
- grant-file-only dependencies without available source,

Strings, powersets, and text records use reference-counted heap payloads. Copying a
value retains its payload, assignment releases the previous payload, and arrays,
structures, procedure parameters, procedure results, and scopes recursively copy or
drop owned elements. Module globals are released after all module bodies run. Setting
`Z200C_RC_STATS=1` prints the number of live payloads at process exit.

Scope, loop, labelled-action, early `EXIT`, and exception-unwinding paths run the
generated cleanup stack before leaving their scopes, so refcounted payloads are
reclaimed on these paths as well.

Exceptions use a generated `setjmp`/`longjmp` handler chain. Unhandled exceptions and
runtime failures print a CHILL-style code and message to stderr and exit with status 1;
they do not abort or produce a core dump. Handler
support uses C `setjmp` semantics: reading an automatic local variable in a handler is
only reliable if that variable was not modified after the protected action called
`setjmp`. Module-level state and heap-backed values are safe. A future runtime frame or
heap-allocated activation records will remove this C limitation.

Unsupported constructs return an `E0601` diagnostic and do not produce a binary.

## Compilation pipeline

```text
source -> lexer/parser -> checker -> minimal C generator -> cc -> native executable
```

The generator currently walks checked AST declarations/actions. A later milestone will
move code generation onto the typed IR so that mode conversions and resolved calls are
shared with the interpreter.

## Runtime ABI

The generated C includes `z200rt.h`. The runtime is compiled from the separately
written `z200rt.c` into `z200rt.o`, archived as `libz200rt.a`, and linked into the
program. The archiver is selected from `Z200C_AR`, then `AR`, and defaults to `ar`.
The runtime contains the C standard-library helpers for refcounted payloads, cleanup
frames, exceptions, text formatting, slices, associations, and access records. Only
the operations used by generated code are exported; implementation helpers and global
state are private to `z200rt.c`. Exception and allocation state is exposed through
`z_handler_current`, `z_handler_set`, `z_exception_current`, and `z_rc_live_count`.
This is the ABI seed for the LLVM backend.
