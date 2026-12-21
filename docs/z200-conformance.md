# Z.200 conformance matrix

Status: **working engineering matrix**, not a conformance claim.

Reference: **ITU-T Recommendation Z.200 (11/99) / ISO/IEC 9496:2003**.
Section numbers follow the official table of contents.

This matrix tracks the project against the whole standard, not just the
documented subset in [conformance.md](conformance.md). It is intentionally
broader than the current claim and should be updated as work lands.

## Legend

Status:

- **✅** implemented and covered by fixtures for the supported subset
- **🟡** partial, simplified, or only covers common cases
- **❌** missing
- **➖** descriptive/reference material, no implementation work

Backends:

- `I` — interpreter (semantic reference)
- `L` — LLVM native backend
- `C` — C fallback (sequential subset only)

`✅` in a backend column means the feature works there for the supported
subset, not that it is standards-complete.

## 1. Introduction

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 1.1–1.12 | Language survey and semantics | ➖ | ➖ | ➖ | ➖ | Descriptive |
| 1.13 | Implementation options | 🟡 | ✅ | ✅ | ✅ | See section 13 and [install.md](install.md) |

## 2. Preliminaries

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 2.1 | Metalanguage | ➖ | ➖ | ➖ | ➖ | Reference only |
| 2.2 | Vocabulary | ✅ | ✅ | ✅ | ✅ | Reserved words, literals |
| 2.3 | Use of spaces | ✅ | ✅ | ✅ | ✅ | |
| 2.4 | Comments | ✅ | ✅ | ✅ | ✅ | `--` and `/* … */` |
| 2.5 | Format effectors | ✅ | ✅ | ✅ | ✅ | Source is UTF-8 |
| 2.6 | Compiler directives | ✅ | ✅ | ✅ | ✅ | Directive clauses are skipped as trivia, which is standards-correct |
| 2.7 | Names and defining occurrences | 🟡 | ✅ | ✅ | ✅ | Module/grant/seize visibility plus public/internal/private moreta component visibility with inherited internal access and private hiding |

## 3. Modes and classes

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 3.1 | General | ➖ | ➖ | ➖ | ➖ | |
| 3.2 | Mode definitions | ✅ | ✅ | ✅ | ✅ | `NEWMODE`, `SYNMODE`, structured modes |
| 3.3 | Mode classification | ✅ | ✅ | ✅ | ✅ | Subset of classes |
| 3.4 | Discrete modes | ✅ | ✅ | ✅ | ✅ | Ints, bool, char, sets, powersets |
| 3.5 | Real modes | ✅ | ✅ | ✅ | ✅ | `FLOAT` only |
| 3.6 | Powerset modes | ✅ | ✅ | ✅ | ✅ | |
| 3.7 | Reference modes | 🟡 | ✅ | ✅ | ✅ | Nested `REF`/`ROW` modes not implemented |
| 3.8 | Procedure modes | ✅ | ✅ | ✅ | ✅ | |
| 3.9 | Instance modes | ✅ | ✅ | ✅ | 🟡 | `INSTANCE` supported; C backend sequential |
| 3.10 | Synchronization modes | ✅ | ✅ | ✅ | ❌ | `EVENT`, `BUFFER`, signals |
| 3.11 | Input-output modes | 🟡 | ✅ | ✅ | 🟡 | `TEXT`, `ACCESS`, `ASSOCIATION` simplified |
| 3.12 | Timing modes | ✅ | ✅ | ✅ | ✅ | `TIME`, `DURATION` |
| 3.13 | Composite modes | 🟡 | 🟡 | 🟡 | 🟡 | Arrays, multidimensional arrays, fixed structures, and slices supported; tagged and tag-less variant structure modes support worst-case layout, parameterized `SIZE` mode arguments, tagged/tag-less variant tuples (unlabelled and `.field`-labelled), and tag-checked field read/write (`TAGFAIL`) for tagged variants |
| 3.14 | Dynamic modes | 🟡 | ✅ | ✅ | ✅ | `DYNAMIC` surface accepted; runtime-parameterized array/string and tagged variant-structure mode arguments supported in predefined routines; dynamic mode locations remain simplified |
| 3.15 | Moreta modes | 🟡 | ✅ | ✅ | ❌ | Module/region/task/interface subset; interface `INCOMPLETE`, `REIMPLEMENT`/`FINAL`, abstract/assignable consistency, inherited visibility, and cross-package `BASED_ON`/`IMPLEMENTS`/abstract/final/assignable metadata are enforced; static dispatch and no OS-thread task model remain |

## 4. Locations and their accesses

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 4.1 | Declarations | ✅ | ✅ | ✅ | ✅ | Subset of attributes |
| 4.2 | Locations | ✅ | ✅ | ✅ | ✅ | Locals, globals, fields, elements, slices |

## 5. Values and their operations

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 5.1 | Synonym definitions | ✅ | ✅ | ✅ | ✅ | `SYN` |
| 5.2 | Primitive values | 🟡 | ✅ | ✅ | ✅ | Supported literal set; no full standard library surface |
| 5.3 | Values and expressions | ✅ | ✅ | ✅ | ✅ | Subset documented in [subset.md](subset.md) |

## 6. Actions

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 6.1 | General | ✅ | ✅ | ✅ | ✅ | |
| 6.2 | Assignment action | ✅ | ✅ | ✅ | 🟡 | Multiple assignment works in interpreter and LLVM for scalar, string, text, powerset, access, array, and record targets; compound assignments complete in interpreter/LLVM; C backend frozen |
| 6.3 | If action | ✅ | ✅ | ✅ | ✅ | |
| 6.4 | Case action | ✅ | ✅ | ✅ | ✅ | Multiple selectors |
| 6.5 | Do action | ✅ | ✅ | ✅ | ✅ | `DO WHILE`, `DO FOR`, `DO FOR EVER` |
| 6.6 | Exit action | ✅ | ✅ | ✅ | ✅ | Labelled exits |
| 6.7 | Call action | ✅ | ✅ | ✅ | ✅ | |
| 6.8 | Result and return action | ✅ | ✅ | ✅ | ✅ | |
| 6.9 | Goto action | ✅ | ✅ | ✅ | ❌ | Interpreter and LLVM support GOTO within and out of nested cleanup scopes (including loops, timing actions, and handled blocks); jumps into nested or sibling scopes are rejected; C backend frozen |
| 6.10 | Assert action | ✅ | ✅ | ✅ | ✅ | |
| 6.11 | Empty action | ✅ | ✅ | ✅ | ✅ | |
| 6.12 | Cause action | ✅ | ✅ | ✅ | ✅ | |
| 6.13 | Start action | ✅ | ✅ | ✅ | ❌ | |
| 6.14 | Stop action | ✅ | ✅ | ✅ | ❌ | |
| 6.15 | Continue action | ✅ | ✅ | ✅ | ❌ | |
| 6.16 | Delay action | ✅ | ✅ | ✅ | ❌ | |
| 6.17 | Delay case action | ✅ | ✅ | ✅ | ❌ | |
| 6.18 | Send action | ✅ | ✅ | ✅ | ❌ | Signals and buffers |
| 6.19 | Receive case action | ✅ | ✅ | ✅ | ❌ | `RECEIVE CASE`, `RECEIVE CASE SET` |
| 6.20 | CHILL built-in routine calls | ✅ | ✅ | ✅ | 🟡 | All Appendix III.2 routines in interpreter/LLVM; runtime-parameterized array/string mode arguments (including unbounded `CHARS`/`WCHARS`/`BOOLS` origins) supported for SIZE/UPPER/LOWER/LENGTH; tagged and tag-less variant-structure mode arguments supported for SIZE; C backend supports scalar value/math, powerset CARD/MAX/MIN, SIZE/UPPER/LOWER, EOLN, and string/mode LENGTH; association/file attributes remain simplified |

## 7. Input and output

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 7.1 | I/O reference model | 🟡 | ✅ | ✅ | 🟡 | Explicit line-record host-file model with attribute checks, connection ownership, implicit disconnection, and truncation; see [association-file-design.md](association-file-design.md) |
| 7.2 | Association values | 🟡 | ✅ | ✅ | 🟡 | Explicit readable/writeable/indexable/sequencible/variable attributes and `MODIFY` mutation; arbitrary record/file models remain out of scope |
| 7.3 | Access values | 🟡 | ✅ | ✅ | 🟡 | Connection tokens, usage/outoffile attributes, sequential/indexed line records, generalized scalar/string/set/powerset/ref/module-mode/structure/array record modes, and explicit `DYNAMIC` variable-length records; variant/dynamic parameterized record modes, non-null `PTR`, and non-value composite fields remain out of scope |
| 7.4 | Built-in routines for I/O | 🟡 | ✅ | ✅ | 🟡 | `READTEXT`, `WRITETEXT`, `READRECORD`/`WRITERECORD`, index helpers, association attributes and modification; composite records with string/bit-string/reference/powerset/module-mode/nested structure/array fields and variable-length `DYNAMIC` records are supported |
| 7.5 | Text input output | 🟡 | ✅ | ✅ | 🟡 | Phased model in [text.md](text.md) |

## 8. Exception handling

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 8.1 | General | ✅ | ✅ | ✅ | ✅ | |
| 8.2 | Handlers | ✅ | ✅ | ✅ | ✅ | Action handlers, `ELSE` |
| 8.3 | Handler identification | 🟡 | ✅ | ✅ | ✅ | Name matching; deeper rules not audited; `THIS_FAIL` raised for task/outside-process `THIS` |

## 9. Time supervision

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 9.1 | General | ✅ | ✅ | ✅ | 🟡 | Interpreter and LLVM timing |
| 9.2 | Timeoutable processes | ✅ | ✅ | ✅ | ❌ | Multiple nested time supervisions with earliest-expiry selection, handler matching, cooperative `WAIT`/`EXPIRED`, `AFTER ... DELAY`, and timeoutable delay/receive/buffer-send/region/task waits |
| 9.3 | Timing actions | ✅ | ✅ | ✅ | 🟡 | `DELAY`, `DELAY CASE`, `AT`, `AFTER` subset |
| 9.4 | Built-in routines for time | 🟡 | ✅ | ✅ | 🟡 | Duration/time constructors and index helpers |

## 10. Program structure

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 10.1 | General | ✅ | ✅ | ✅ | ✅ | |
| 10.2 | Reaches and nesting | 🟡 | ✅ | ✅ | ✅ | Module nesting; deeper reach rules not audited |
| 10.3 | Begin-end blocks | ✅ | ✅ | ✅ | ✅ | |
| 10.4 | Procedure specifications and definitions | ✅ | ✅ | ✅ | ✅ | Includes PRE/POST conditions |
| 10.5 | Process specifications and definitions | ✅ | ✅ | ✅ | ❌ | |
| 10.6 | Modules | ✅ | ✅ | ✅ | ✅ | `SPEC`/`BODY` |
| 10.7 | Regions | ✅ | ✅ | ✅ | ❌ | |
| 10.8 | Program | ✅ | ✅ | ✅ | 🟡 | Main module body runs as a cooperative scheduler coroutine; C backend remains sequential |
| 10.9 | Storage allocation and lifetime | 🟡 | ✅ | ✅ | 🟡 | `GETSTACK` treated like `ALLOCATE` |
| 10.10 | Constructs for piecewise programming | 🟡 | ✅ | ✅ | 🟡 | Contexts, remote pieces, grant/seize subset |
| 10.11 | Genericity | ✅ | ✅ | ✅ | ✅ | `MODE`, `SYN`, `PROC` generics |

## 11. Concurrent execution

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 11.1 | Processes, tasks, threads and definitions | 🟡 | ✅ | ✅ | ❌ | Cooperative processes/tasks with FIFO round-robin fairness and task-call priorities; no OS threads |
| 11.2 | Mutual exclusion and regions | ✅ | ✅ | ✅ | ❌ | Region locking |
| 11.3 | Delaying of a thread | ✅ | ✅ | ✅ | ❌ | Event/wait priorities: highest priority first, FIFO ties |
| 11.4 | Re-activation of a thread | ✅ | ✅ | ✅ | ❌ | Signals, buffers, events; priority ordering across `RECEIVE CASE` alternatives and delayed buffer senders |
| 11.5 | Signal definition statements | ✅ | ✅ | ✅ | ❌ | |
| 11.6 | Completion of region and task locations | ✅ | ✅ | ✅ | ❌ | Task shutdown |

## 12. General semantic properties

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 12.1 | Mode rules | 🟡 | ✅ | ✅ | ✅ | Documented subset |
| 12.2 | Visibility and name binding | 🟡 | ✅ | ✅ | ✅ | Module/grant/seize rules plus public/internal/private moreta component visibility, inherited internal access, inherited private hiding, base-mode call checks, interface component rules, and cross-package visibility metadata; full visibility graph remains simplified |
| 12.3 | Case selection | ✅ | ✅ | ✅ | ✅ | |
| 12.4 | Definition and summary of semantic categories | ➖ | ➖ | ➖ | ➖ | Reference |

## 13. Implementation options

| Clause | Area | Status | I | L | C | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 13.1 | Implementation-defined built-in routines | 🟡 | ✅ | ✅ | 🟡 | Growing; standard value routines are being added incrementally |
| 13.2 | Implementation-defined integer modes | ✅ | ✅ | ✅ | ✅ | 16/32/64-bit `SHORT_INT`/`INT`/`LONG_INT` |
| 13.3 | Implementation-defined floating point modes | 🟡 | ✅ | ✅ | ✅ | One `FLOAT` mode |
| 13.4 | Implementation-defined process names | 🟡 | ✅ | ✅ | ❌ | Internal naming only |
| 13.5 | Implementation-defined handlers | ✅ | ✅ | ✅ | ✅ | |
| 13.6 | Implementation-defined exception names | ✅ | ✅ | ✅ | ✅ | Documented runtime failures |
| 13.7 | Other implementation-defined features | 🟡 | ✅ | ✅ | ✅ | Mixed; needs a consolidated list |

## Appendices

| Appendix | Area | Status | Notes |
| --- | --- | --- | --- |
| I | Character set for CHILL | 🟡 | UTF-8 source; standard charset mapping not audited |
| II | Special symbols | ✅ | |
| III | Special simple name strings | ✅ | Reserved words complete; all Appendix III.2 predefined names implemented (tracked in [z200-predefined.md](z200-predefined.md)); some III.3 exception names remain missing |
| IV | Program examples | 🟡 | External `chill-test` examples cover many, not all 32 |
| V | Decommitted features | ➖ | Not required |
| VI | Index of production rules | ➖ | Reference |

## Summary by status

Counts are a quick snapshot, not a conformance score:

- ✅ complete for the supported subset: core modes, actions, procedures,
  modules, exceptions, arrays, processes, regions, signals.
- 🟡 partial/simplified: I/O and association/access, text, predefined routines,
  references/dynamic modes, storage, piecewise programming,
  semantics rules, implementation options.
- ❌ missing: some concurrency surface in the C backend.

## Priority gaps toward full Z.200

1. **Input/output, association, and access model** (7.1–7.5) — largest subsystem.
2. **Standard predefined routines and attributes** (6.20, 13.1, Appendix III).
3. **Compiler directives** (2.6).
4. **References, dynamic modes, storage lifetimes** (3.7, 3.14, 10.9).
5. **Conformance evidence**: map every row to fixtures and audit Appendix IV
   examples.

## Maintenance rule

- Every new feature should update the affected rows and link tests.
- A row may be ✅ only when the interpreter and LLVM backend agree, unless the
  row is explicitly backend-specific.
- C-backend gaps are tracked separately; the C backend is a sequential fallback,
  not the conformance target.
