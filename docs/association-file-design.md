# Association and file model design

Status: **updated for 1.17**.

`z200c` implements an explicit line-record association/access model. The 1.0
baseline froze the simplified model; 1.17 completes its attribute, modification,
and connection semantics.

## Current model

- `ASSOCIATION` stores an implementation-defined host-file path plus explicit
  `existing`, `readable`, `writeable`, `indexable`, `sequencible`, and
  `variable` attributes.
- `ACCESS CHARS` / `ACCESS WCHARS` describe line-record access.
- `CONNECT`/`DISCONNECT`, usage and position controls are implemented.
- `CONNECT` enforces association attributes, usage directions, indexable vs
  sequencible connections, the sequential `READWRITE` restriction, and
  implicit disconnection of a previously connected access location.
- Sequential `WRITEONLY` connections truncate records at the connection point.
- Sequential and indexed reads/writes are supported.
- `READRECORD`/`WRITERECORD` use line-based records.
- Text locations have access sub-locations and can connect to the same model.
- `DISSOCIATE` implicitly disconnects connected access locations.
- `MODIFY` accepts impl-defined parameters: `USAGE` values (`READONLY`,
  `WRITEONLY`, `READWRITE`) update readable/writeable attributes; string
  commands such as `"READABLE"`, `"NOT WRITEABLE"`, `"INDEXABLE"`,
  `"SEQUENCIBLE"`, and `"VARIABLE"` update the named boolean attributes.
  Unknown parameters raise `MODIFYFAIL`.

## Remaining non-goals

The model still does not claim:

- arbitrary host file systems or devices,
- random access outside indexed `ACCESS` modes,
- generalized record modes beyond narrow/wide character line records,
- a stable cross-version runtime file-format contract.

## Rationale

A complete Z.200 file model would require a separate I/O architecture, richer
attribute mutation semantics, and new tests across interpreter and both native
backends. The current line-record model is sufficient for the supported subset and
is already integrated with text locations.

## Verification

Current coverage includes:

- association lifecycle,
- existence/readable/writeable/indexable/sequencible/variable attributes,
- indexed access and range failures,
- text access sub-locations,
- usage and position controls,
- permission-sensitive readable/writeable behaviour,
- text/access diagnostics.

## Future extension

Future file-model work beyond the line-record model should add generalized
record modes and an explicit record codec while preserving interpreter/LLVM
parity and the existing line-record fixtures.
