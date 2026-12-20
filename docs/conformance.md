# z200-chill conformance statement

Status: **pre-1.0 working statement**. This document defines what `z200c` claims
to support, what it does not claim, and how the supported subset is verified.

Normative reference: **ITU-T Z.200 (11/99) / ISO/IEC 9496:2003**.

`z200c` implements a documented subset of CHILL. It is not a complete Z.200
implementation and it is not a GNU CHILL compatibility compiler.

The broader, clause-by-clause view against the full recommendation is tracked in
[z200-conformance.md](z200-conformance.md), with the predefined-name and
exception-name inventory in [z200-predefined.md](z200-predefined.md). These are
engineering trackers, not a conformance claim.

## 1. Execution models

`z200c` has three execution paths:

| Path | Command | Role |
| --- | --- | --- |
| Interpreter | `z200c run` | Semantic reference |
| LLVM backend | `z200c compile` | Default native backend, including concurrency and moreta |
| C backend | `z200c compile --backend=c` | Sequential portable fallback |

Backend selection can also be set with:

```toml
[build]
backend = "llvm"
```

CLI selection overrides the manifest. `--llvm` is an alias for
`--backend=llvm`.

## 2. Supported language areas

The following areas are implemented in the supported subset. Backend differences
are noted where they matter.

- Lexical structure, comments, compiler directive clauses (ignored as
  semantically inert), literals, and uppercase reserved words.
- Modes:
  - `SHORT_INT`, `INT`, `LONG_INT` with target widths 16/32/64,
  - `FLOAT`, `BOOL`, `CHAR`, `WCHAR`,
  - `CHARS`, `CHARS(n)`, `CHARS(n) VARYING` and wide counterparts,
  - `BOOLS`, `BOOLS(n)`, `BOOLS(n) VARYING`,
  - `TEXT(n)`, `WTEXT(n)`, indexed and `DYNAMIC` surface syntax,
  - arrays, multidimensional arrays, slices, structures, sets, powersets,
  - `REF`, `PTR`, `ROW`, `NULL`, `ACCESS`, `ASSOCIATION`, `EVENT`, `BUFFER`,
  - `DURATION`, `TIME`, `INSTANCE` (including declared `TIME`/`DURATION`
    locations),
  - module, region, task, and interface moreta modes.
- Declarations and initialization.
- Expressions, conversions, comparisons, arithmetic, string and bit-string
  operations, including the `ABS`, `PRED`, `SUCC`, `NUM`, `CARD`, `MAX`, `MIN`,
  `LENGTH` for strings, text, events, and buffers, layout-based `SIZE`,
  `UPPER`/`LOWER` for integer, float, char, string, array, and indexed text
  modes, `EOLN`, `WAIT`, `EXPIRED`, `INTTIME`, named, inline, and
  runtime-parameterized array/string mode arguments for
  `SIZE`/`UPPER`/`LOWER`/`LENGTH`, including unbounded `CHARS`/`WCHARS`/`BOOLS`
  origins, tagged variant-structure mode arguments for `SIZE`, tagged variant
  field runtime access/assignment (`TAGFAIL`), and tag-less parameterized
  structure mode arguments, and floating-point math predefined routines.
- Assignments, including multiple assignment (`a, b := value`, including
  aggregate array/record targets), structure tuples (positional and `.field`
  labelled, including tagged and tag-less variant compositions), all standard
  compound assignment operators (`:=`, `+:=`, `-:=`, `*:=`, `/:=`, `//:=`,
  `OR:=`, `XOR:=`, `AND:=`, `MOD:=`, `REM:=`, `**:=`), and array/slice/field
  targets.
- Control flow: `IF`, `CASE`, `DO WHILE`, `DO FOR`, `DO FOR EVER`, `EXIT`,
  `GOTO` (interpreter and LLVM, including leaving nested cleanup scopes),
  `BEGIN`, labelled actions.
- Procedures and calls:
  - `IN`, `OUT`, `INOUT`, `LOC`,
  - `RETURNS`, `RESULT`, `RETURN`,
  - `PRE`/`POST` assertions (`PREFAIL`/`POSTFAIL`),
  - recursion,
  - static exception-flow checks.
- Modules and packages:
  - `SPEC`/`BODY`, nested modules, contexts, remote pieces,
  - `GRANT`/`SEIZE`, `GRANT ALL`, `SEIZE ALL`, `PREFIXED`, `TO`, `FORBID`,
  - package and grant-file dependencies.
- Exceptions:
  - `CAUSE`, `ASSERT`, action handlers, `ELSE`,
  - exception lists and implicit runtime failures,
  - `THIS_FAIL` when `THIS` executes outside a process or in a task location.
- Generics:
  - procedure/module/region/process/moreta-mode templates over `MODE`, `SYN`,
    and `PROC`.
- Moreta objects:
  - module, region, task, and interface modes,
  - `BASED_ON`, `IMPLEMENTS`, `ABSTRACT`, `FINAL`, `ASSIGNABLE`,
  - constructors, destructors, invariants, `SELF`,
  - nested mode components,
  - per-object region locking and task workers.
- Concurrency:
  - `PROCESS`, `START`, `STOP`, `THIS`, `INSTANCE`,
  - `EVENT`, `DELAY`, `DELAY CASE`, `CONTINUE`,
  - `SIGNAL`, `SEND`, targeted sends, priorities,
  - `RECEIVE CASE`, `RECEIVE CASE SET`,
  - buffers, timing actions, virtual time, bounded scheduling.
- Runtime diagnostics:
  - source locations in LLVM runtime failures,
  - process stack-overflow diagnostics,
  - deadlock reporting.

Detailed backend coverage is in:

- [subset.md](subset.md)
- [backend.md](backend.md)
- [llvm.md](llvm.md)
- [llvm-concurrency.md](llvm-concurrency.md)
- [llvm-text.md](llvm-text.md)
- [moreta.md](moreta.md)
- [text.md](text.md)

## 3. Backend guarantees

### Interpreter

The interpreter is the semantic reference for the supported subset. New language
behavior should be implemented or validated in the interpreter first when
practical.

### C backend

The C backend intentionally implements a **sequential native subset**. It does not
implement moreta objects, concurrency, or timing supervision, and its predefined-call
coverage is partial. It is the explicit portable fallback via `--backend=c`; LLVM is
the default as of 1.0.

As of 1.16 the C backend is frozen as maintenance-only: the supported subset is
tracked by `tests/native_run_ok.txt` and the `native_run_ok_fixture_gate` test. See
[backend.md](backend.md) for the freeze policy and revisit plan.

### LLVM backend

The LLVM backend implements the broad native subset, including moreta and
cooperative concurrency. It is opt-in.

The LLVM runtime ABI is versioned internally (`Z200_RUNTIME_ABI_VERSION`) but is
not a stable public ABI. Runtime source/headers are shipped with `z200c` and
compiled package-locally.

## 4. Explicitly not claimed

The following are not part of the current conformance claim:

- complete Z.200 conformance;
- GNU CHILL compiler compatibility or GNU dialect acceptance;
- full Z.200 file/association modelling;
- complete moreta visibility/inheritance rules beyond the documented subset;
- priority/fairness guarantees for the cooperative scheduler;
- running the main module body as a coroutine;
- stable public LLVM runtime ABI;
- production-level performance guarantees;
- full debug-info/DWARF emission.

See “Known limitations” in [subset.md](subset.md) and [moreta.md](moreta.md).

## 5. Frozen 1.0 scope decisions

The following areas are deliberately frozen for the supported-subset 1.0:

- [Moreta visibility and interface scope](moreta-visibility-design.md)
- [Association and file-model scope](association-file-design.md)

Both documents define explicit non-goals as well as supported behaviour.

Performance baselines and regression policy are tracked in
[performance.md](performance.md).

## 6. Verification gate

A release is considered conformant for this subset only when:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

passes, plus:

- every `tests/run_ok/*.ch` fixture runs under the interpreter;
- every `tests/run_ok/*.ch` fixture compiles and runs under `--backend=llvm`;
- every `tests/run_fail/*.ch` fixture produces its expected diagnostic under the
  interpreter and LLVM backend where applicable;
- external `corrected/all-examples*.ch` examples compile under LLVM;
- finite/bounded external examples run;
- `examples/pipeline` runs under `--llvm`.

Parser, semantic, and runtime fixture suites are the source of truth for the
supported subset.

## 7. 1.0 gate criteria

Before a 1.0 claim, the project still needs:

1. a frozen runtime ABI policy;
2. an explicit default-backend decision;
3. final moreta visibility/interface scope;
4. final association/file model scope;
5. a performance baseline for representative workloads;
6. documented installation/packaging expectations;
7. a frozen grant-file schema, renumbered to schema 1 at the 1.0 boundary;
8. a frozen LLVM runtime ABI policy.

The default-backend policy is documented in [backend-default.md](backend-default.md):
as of 1.0 LLVM is the default, with `--backend=c` remaining the explicit portable
fallback.

Grant-file schema versions are independent of compiler release versions. During
0.x the schema may change freely. At 1.0 the format is frozen and renumbered as
schema 1; later breaking changes increment the schema number.

The LLVM runtime ABI remains internal during 0.x. At 1.0 the package-local runtime
model and ABI generation 1 are frozen as the supported deployment model; later
breaking changes increment the runtime ABI version.

Anything outside this statement remains an extension or a known limitation, not a
1.0 compatibility promise.
