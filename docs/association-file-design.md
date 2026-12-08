# Association and file model design

Status: **1.0 scope decision**.

`z200c` implements a simplified association/access model based on line records. This
note defines what 1.0 freezes and what stays out of scope.

## Current model

- `ASSOCIATION` stores an implementation-defined host-file path.
- `ACCESS CHARS` / `ACCESS WCHARS` describe line-record access.
- `CONNECT`/`DISCONNECT`, usage and position controls are implemented.
- Sequential and indexed reads/writes are supported.
- `READRECORD`/`WRITERECORD` use line-based records.
- Text locations have access sub-locations and can connect to the same model.
- `READABLE`/`WRITEABLE` reflect host-file access.
- `MODIFY(association)` validates but accepts no modification parameters.

## 1.0 decision

Freeze the simplified line-record model for 1.0.

1.0 does **not** claim complete Z.200 file handling. In particular:

- no arbitrary file models,
- no `MODIFY` attribute mutation parameters,
- no random access outside indexed `ACCESS` modes,
- no complete association attribute semantics beyond the documented model,
- no generalized record modes beyond narrow/wide character line records.

These are explicit non-goals.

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

Future file-model work should be a separate design phase with:

- explicit association attribute semantics,
- a defined record/file abstraction,
- interpreter/LLVM parity from the start,
- external example coverage,
- no silent change to existing line-record programs.
