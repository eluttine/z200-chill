# Z.200 predefined names and exception inventory

Status: **working inventory** (Appendix III of ITU-T Z.200 (11/99)).

This is the detailed companion to [z200-conformance.md](z200-conformance.md).
It tracks the standard predefined simple names and exception names against the
current implementation.

## Appendix III.2 — Predefined simple names

### Implemented

Modes and constants:

`ASSOCIATION`, `BOOL`, `CHAR`, `DURATION`, `FALSE`, `FLOAT`, `INSTANCE`,
`INT`, `NULL`, `PTR`, `TIME`, `TRUE`, `WCHAR`

Allocation and references:

`ALLOCATE`, `GETSTACK`, `TERMINATE`

Text access, record, and index operations:

`CONNECT`, `DISCONNECT`, `EOLN`, `GETTEXTACCESS`, `GETTEXTINDEX`,
`GETTEXTRECORD`, `OUTOFFILE`, `SETTEXTACCESS`, `SETTEXTINDEX`,
`SETTEXTRECORD`

Association and access operations:

`ASSOCIATE`, `CREATE`, `DELETE`, `DISSOCIATE`, `EXISTING`, `GETASSOCIATION`,
`GETUSAGE`, `INDEXABLE`, `ISASSOCIATED`, `MODIFY`, `READABLE`, `SEQUENCIBLE`,
`USAGE`, `VARIABLE`, `WRITEABLE`

`MODIFY` accepts no modification parameters yet; see
[association-file-design.md](association-file-design.md).

I/O transfer and record operations:

`READRECORD`, `READTEXT`, `WHERE` (`FIRST`, `LAST`, `SAME`),
`WRITERECORD`, `WRITETEXT`

Usage options:

`READONLY`, `WRITEONLY`, `READWRITE`

Time construction:

`ABSTIME`, `DAYS`, `HOURS`, `MILLISECS`, `MINUTES`, `SECS`

Predefined value routines:

`ABS`, `ARCCOS`, `ARCSIN`, `ARCTAN`, `CARD`, `COS`, `EXP`, `LENGTH`, `LN`,
`LOG`, `LOWER`, `MAX`, `MIN`, `NUM`, `PRED`, `SIN`, `SIZE`, `SQRT`, `SUCC`,
`TAN`, `UPPER`

### Missing

| Name | Area | Notes |
| --- | --- | --- |
| `EXPIRED` | Time supervision (9.4) | Requires timeoutable-process work |
| `INTTIME` | Time supervision (9.4) | Action assigning Gregorian components |
| `WAIT` | Time supervision (9.4) | Requires timeoutable-process work |

## Appendix III.3 — Exception names

### Raised by the implementation

`ALLOCATEFAIL`, `ASSERTFAIL`, `ASSOCIATEFAIL`, `CONNECTFAIL`, `CREATEFAIL`,
`DELAYFAIL`, `DELETEFAIL`, `EMPTY`, `INVFAIL`, `NOTASSOCIATED`, `NOTCONNECTED`,
`OVERFLOW`, `RANGEFAIL`, `READFAIL`, `SENDFAIL`, `SPACEFAIL`, `TEXTFAIL`,
`WRITEFAIL`

### Missing

| Exception | Area |
| --- | --- |
| `MODIFYFAIL` | Association modification |
| `POSTFAIL` | Shared-variable post action |
| `PREFAIL` | Shared-variable pre action |
| `TAGFAIL` | Tag/value mismatch for variant/dynamic modes |
| `THIS_FAIL` | `THIS` misuse |
| `TIMERFAIL` | Time supervision |
| `UNDERFLOW` | Arithmetic underflow |

Some of these belong to features not implemented in the subset (shared-variable
pre/post actions, full timer supervision, variant modes); the rest are missing
runtime paths. `UNDERFLOW` applies to cross-real-mode conversions, which cannot
occur with the single implementation-defined `FLOAT` mode.

## Related implementation options (section 13)

- Integer modes: `SHORT_INT` (16), `INT` (32), `LONG_INT` (64).
- Floating point: single `FLOAT` (64-bit IEEE).
- Implementation-defined built-ins: `WRITE`, `WRITELINE`, `READLINE`.

## Maintenance

- Update this file with [z200-conformance.md](z200-conformance.md) whenever a
  predefined name or exception is added or changes status.
- Names in this list are not reserved keywords in the compiler; they are
  predefined identifiers resolved by sema/parser.
