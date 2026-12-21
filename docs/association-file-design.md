# Association and file model design

Status: **updated for 1.17**.

`z200c` implements an explicit line-record association/access model. The 1.0
baseline froze the simplified model; 1.17 completes its attribute, modification,
and connection semantics.

## Current model

- `ASSOCIATION` stores an implementation-defined host-file path plus explicit
  `existing`, `readable`, `writeable`, `indexable`, `sequencible`, and
  `variable` attributes.
- `ACCESS CHARS` / `ACCESS WCHARS` describe line-record access; generalized
  scalar/structure/string/array record modes are also supported.
- `CONNECT`/`DISCONNECT`, usage and position controls are implemented.
- `CONNECT` enforces association attributes, usage directions, indexable vs
  sequencible connections, the sequential `READWRITE` restriction, and
  implicit disconnection of a previously connected access location.
- Sequential `WRITEONLY` connections truncate records at the connection point.
- Sequential and indexed reads/writes are supported.
- `READRECORD`/`WRITERECORD` use line-based storage, including hexadecimal
  records for generalized binary record modes.
- Text locations have access sub-locations and can connect to the same model.
- `DISSOCIATE` implicitly disconnects connected access locations.
- `MODIFY` accepts impl-defined parameters: `USAGE` values (`READONLY`,
  `WRITEONLY`, `READWRITE`) update readable/writeable attributes; string
  commands such as `"READABLE"`, `"NOT WRITEABLE"`, `"INDEXABLE"`,
  `"SEQUENCIBLE"`, and `"VARIABLE"` update the named boolean attributes.
  Unknown parameters raise `MODIFYFAIL`.

## Generalized record modes

`ACCESS` supports record modes beyond narrow/wide character line records:
scalar integers/ranges, `FLOAT`, `BOOL`, `CHAR`/`WCHAR`, `BOOLS`/bounded bit
strings, named set and powerset modes, fixed structures composed of those modes
and nested structures, assignable module modes (variable components), and fixed
arrays/multidimensional arrays of those elements. Structures and arrays may
contain string/bit-string fields, references/rows, `PTR` (NULL only), and
nested composite values. References and rows encode a presence tag followed by
the referenced value; decoding allocates a new location containing that value.
Binary records use packed little-endian bytes for fixed scalar/range
structure/array records and a recursive length-prefixed encoding for composite
records with variable-length or owned fields; both are stored as hexadecimal
line records so the same sequential/indexed transfer, positioning, and
attribute rules apply. Scalar string record modes (`CHARS`, `WCHARS`,
bounded/varying forms) remain line-text records.

`ACCESS record-mode DYNAMIC` is accepted when the record mode is variable
length (a varying string/bit string, or a composite containing one). Explicit
`DYNAMIC` on a fixed record mode is rejected. Dynamic parameterized array and
variant-structure record modes remain unsupported. Non-null `PTR` record values
are rejected with `WRITEFAIL`; only `NULL` pointer values are transferable.

## Remaining non-goals

The model still does not claim:

- arbitrary host file systems or devices,
- random access outside indexed `ACCESS` modes,
- variant-structure record modes, dynamic parameterized array/variant record
  modes, non-null `PTR` record values, abstract/non-assignable moreta record
  modes, and non-value fields such as association, access, event, buffer, or
  text modes,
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
- text/access diagnostics,
- generalized scalar/range, bit-string, set/powerset, reference/row, NULL-PTR,
  assignable module-mode, structure, nested string/string-array,
  multidimensional-array, wide-character, and explicit DYNAMIC record modes.

## Future extension

Future file-model work beyond the documented record model should add richer
host-file/device support, variant/dynamic parameterized record modes, and
reference graph encoding while preserving interpreter/LLVM parity and the
existing fixtures.
