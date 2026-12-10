# LLVM Backend

`z200c compile [path]` emits textual LLVM IR and invokes `clang` to produce
`target/z200c/<package>-llvm`. `--backend=llvm` and `--llvm` remain explicit
selectors. The C backend is available with `--backend=c`. Packages may also set
`backend = "llvm"` or `backend = "c"` under `[build]`.

LLVM compilation defaults to `-O2` with LTO; set `Z200C_LLVM_OPT` to override
optimization and `Z200C_LLVM_LTO=0` to disable link-time optimization. A
previous `-O1`/`-O2` hang came from copying large array components by value in
moreta methods; method array components are now aliased to the object storage, so
optimized builds are fast again.

## Current scope

- scalar integer modes (`SHORT_INT`, `INT`, `LONG_INT`) represented as `i64`,
  with runtime `OVERFLOW` checks against the configured width on arithmetic
  results, variable/global/field/array-element storage, initializers, `IN`,
  `OUT`, and `INOUT` parameters, and procedure results
- `BOOL` (`i1`), `CHAR` (`i32`), `FLOAT` (`double`), and string literals (`ptr`)
- module and local variables and initializers
- integer/float arithmetic (including integer `**`), comparisons, boolean
  operators, unary negation/not
- integer and `FLOAT(...)` conversions
- procedures with `IN`, `OUT`, `INOUT`, and `LOC` parameters, including scalar,
  string, structure, and array modes,
- procedure calls
- `ASSERT`
- `IF` / `ELSE`
- `CASE` with one or more selectors, ranges, typed labels, `ELSE`, and `(*)`
- string variables and literals:
  - ownership-aware assignment, concatenation, and `//:=`,
  - equality and ordering comparisons,
  - cleanup of string locals, temporaries, string arrays, and module globals,
  - string arrays,
  - `READLINE`,
  - `Z200C_RC_STATS=1` reporting through the runtime,
- named structure modes:
  - `UNDEFINED` reads for uninitialized local scalar/structure field paths and
    module-global structure field paths, using runtime defined flags,
  - scalar and nested structure fields,
  - field reads and writes,
  - whole-structure assignment,
  - structure parameters and results, including ownership-aware string fields,
  - arrays of structures, including structures with string fields,
  - structure equality, including nested string fields,
  - string fields with ownership-aware field, whole-structure, and element
    assignment and scope cleanup,
- `RANGE(low:high)` modes:
  - `i64` representation,
  - runtime `RANGEFAIL` checks on variable, field, initializer, argument, and
    procedure-result storage,
  - range values through procedure calls and results,
- references (`REF M`):
  - address-of variables, array elements, structure fields, and array elements of
    structures,
  - dereference reads and writes, including string targets,
  - field and index selection through references (`r->.x`, `r->(i)`),
  - equality comparison and `NULL`,
  - runtime null-dereference checks,
  - `REF` parameters and results,
  - `REF` fields inside structures,
  - `ROW M` and untyped `PTR` locations, including `ptr->Mode.field`,
  - heap `ALLOCATE` / `GETSTACK` for module modes, structures, integers,
    strings, text, and powersets, with `TERMINATE` cleanup,
  - `GETSTACK` currently aliases `ALLOCATE`, matching the interpreter,
- bit strings (`BOOLS`, `BOOLS(n)`, fixed and `VARYING`) of arbitrary length:
  - fixed and varying length checks,
  - `B'...'`, `O'...'`, and `H'...'` literals,
  - `NOT`, `AND`, `OR`, `XOR`, `//`, equality, and ordering,
  - bit-string arrays,
- one- and multidimensional arrays:
  - array literals and initializers,
  - indexed reads and writes,
  - whole-array copying,
  - constant-bound one- and multidimensional slices,
  - dynamic one-dimensional slices with runtime bounds and length checks,
  - static and dynamic slice assignment targets,
  - equality with arrays and other slices,
  - arrays of references (`REF`, `ROW`, and untyped `PTR`) and module-mode
    objects,
  - fixed array parameters, including slices and array literals as arguments,
  - array results through a caller-provided result buffer,
  - runtime bounds checks,
- `DO WHILE`, `DO FOR`, `DO FOR EVER`
- unlabelled and labelled `EXIT`
- `BEGIN` blocks and local declarations
- `WRITE` / `WRITELINE` for string, integer, boolean, character, float, and
  text-location values
- `TEXT(n)` and `WTEXT(n)` locations:
  - text length checks with `TEXT`/`WTEXT` diagnostics,
  - module and local storage, initialization, and cleanup,
  - assignment from `CHARS`/`CHARS(n) VARYING` values,
  - text-to-text copy assignment,
  - `%ZText` fields in structures,
  - conversion to `CHARS` for `WRITE`/`WRITELINE`,
  - `WRITETEXT` for `TEXT(n)` and `CHARS` targets, including literal text,
    integer, binary/octal/hex, boolean, character, string, and float
    conversions, fixed and variable widths, and padding/overflow flags,
  - `READTEXT` into integer, boolean, character, string, and float targets,
    including explicit indices and fixed/variable widths,
  - text index attributes (`GETTEXTINDEX`/`SETTEXTINDEX`), explicit-index
    transfers, and indexed `TEXT(n) low:high` modes,
  - editing codes (`%>`, `%<`, `%T`, `%nS`) and io-control codes for both
    `WRITETEXT` and `READTEXT`,
  - `=`/`/=` between text locations, and between text and `CHARS`,
  - character ordering/equality comparisons,
  - `WTEXT` uses the UTF-8-backed text runtime with code-point-aware assignment,
    writing, reading, padding widths, editing/IO codes, and text indices,
  - see [llvm-text.md](llvm-text.md) for the remaining text work
- `BUFFER[(length)] mode` declarations as opaque storage, so buffer-heavy
  declaration modules compile; `SEND`/`RECEIVE` and the concurrency model are
  still unsupported,
- inherited nested mode components as method-local types,
- nested body modules and reach exports (`STMT MODULE`, `GRANT`/`SEIZE`
  between sibling nested modules),
- module linking for statically compiled packages:
  - module-level globals, procedures, and modes brought in through `SEIZE`,
  - multi-file `[build] sources`,
  - package-directory dependency linking,
- powersets:
  - `POWERSET` locals, globals, and structure fields with cleanup,
  - literals including ranges (`[1, 3:5]`, `['A':'C', 'x']`, `[]`),
  - `IN`, equality, subset/superset comparisons,
  - `+` (union), `*` (intersection), `-` (difference),
  - `POWERSET` parameters and results,
  - arrays of powersets, including whole-array copy, element assignment,
    equality, and per-element cleanup,
- concurrency phase 1b:
  - `PROCESS` definitions and `START`/`STOP`, including `IN` and `LOC` process
    parameters with `LOC` copy-back on process exit,
  - cooperative runtime scheduler with per-process stacks,
  - `EVENT`, `DELAY`, `CONTINUE`, and `DELAY CASE`,
  - `AFTER`/`AT`/`CYCLE` timers and `TIMEOUT` handlers,
  - `SIGNAL`, `SEND`, targeted sends, `RECEIVE CASE`/`SET`, scalar payloads, and
    `ELSE`,
  - `BUFFER` storage, capacity blocking, FIFO/priority ordering, and mixed
    signal/buffer receives,
  - `THIS`/`INSTANCE` process values,
  - `REGION` module and object mutual exclusion,
  - `TASK` object method calls as async, lock-serialized processes,
  - nested `START` from process bodies,
  - deadlock reporting when blocked processes remain at shutdown,
  - deterministic virtual time for timer tests (`Z200C_VIRTUAL_TIME=1`),
  - cooperative yields at process statement/loop boundaries and bounded runs via
    `Z200C_MAX_PROCESS_STEPS`,
  - event lengths, priorities, and multi-event waits,
  - module-body pumping at `START`,
  - process-local exception handlers and cleanup,
  - see [llvm-concurrency.md](llvm-concurrency.md),
- module-mode (moreta) objects, phase 1:
  - `MODULE BODY` and SPEC/BODY paired modes,
  - flattened base-first inheritance layouts,
  - variable components with initializers,
  - static method calls with copy-in/copy-out,
  - constructors and destructors for declared objects,
  - `SELF` field access and sibling calls, with nested-call refresh of the
    caller's component copy,
  - nested mode components (`Mode!Component`) and qualified field access,
  - heap objects: `ALLOCATE(Mode, (args))` and `TERMINATE` with destructor and
    field cleanup,
  - base-mode calls (`Base!Method(...)`),
  - top-level `SYNMODE`/`NEWMODE` module-mode definitions,
  - nested modes inside top-level modes, including `Mode!Component` references
    and nested struct fields,
  - invariants raising `INVFAIL`,
  - see [llvm-moreta.md](llvm-moreta.md),
- associations and access modes:
  - `ASSOCIATION` and `ACCESS [(index)] mode` declarations, assignment, cleanup,
    and parameters,
  - `ASSOCIATE`/`DISSOCIATE`, `CREATE`/`DELETE`, `ISASSOCIATED`,
  - `EXISTING`/`READABLE`/`WRITEABLE`/`INDEXABLE`/`SEQUENCIBLE`/`VARIABLE`,
  - `CONNECT`/`DISCONNECT` for text and access locations, with usage/where/index,
  - `GETUSAGE`, `OUTOFFILE`, `GETASSOCIATION`,
  - `READRECORD`/`WRITERECORD` for sequential and indexed access,
  - text sub-locations `GETTEXTACCESS`/`SETTEXTACCESS` and
    `GETTEXTRECORD`/`SETTEXTRECORD`,
- exceptions and handlers:
  - `CAUSE` and handled actions (`BEGIN … END ON (...) … END;`),
  - module-level and procedure-level handlers,
  - `ELSE` handling and re-raise when no alternative matches,
  - runtime checks (`ASSERTFAIL`, `OVERFLOW`, `RANGEFAIL`, ...) unwinding to the
    nearest handler,
  - propagation from a callee to a caller's handler,
  - handled `BEGIN` blocks keep their declarations visible to handler actions,
  - see [llvm-exceptions.md](llvm-exceptions.md) for the `setjmp`/`longjmp` ABI,
- linkage against `libz200rt.a` for checked integer arithmetic, division/modulo,
  assertion failures, exception handlers, and runtime diagnostics

The backend lowers typed IR bodies (`ir::lower`) and uses AST declarations for globals,
procedures, and local declaration structure.

## Explicitly unsupported for now

- sets beyond scalar set values
- bounds checks beyond scalar integer overflow, division by zero, `RANGE`,
  arrays, slices, text records, bounded strings, and bounded bit strings
- dynamic module dispatch and cross-package grants beyond linked `SEIZE`
  variables and procedures
- process stack-overflow diagnostics are supported via guard pages and a
  signal handler reporting `STACKOVERFLOW`
  (design: [llvm-concurrency.md](llvm-concurrency.md))
- generics
- `BUFFER` operations (`SEND`, `RECEIVE CASE`, buffer waits)

Unsupported constructs return a diagnostic containing the backend name and the
unsupported construct. Runtime failures emitted by generated statements include
source locations as `file:line:column`.

Set `Z200C_LLVM_DEBUG=1` to emit DWARF line-table metadata; see
[debug-info.md](debug-info.md).

## Tests

LLVM CLI tests are skipped when `clang` is not on `PATH`.

The first vertical slice covers hello-world output, scalar arithmetic/control flow,
procedures, calls, assertions, and diagnostic behavior for unsupported constructs.
