# 1.18 development plan

Branch: `1.18-dev`

Release focus: **conformance completion**.

## Completed

- Full timeoutable process model: nested time-supervision stacks, earliest-expiry
  and handler-id matching, cooperative `WAIT`/`EXPIRED`, `AFTER ... DELAY`
  activation, timeoutable waits, and `CYCLE` checks in interpreter and LLVM.
- Cross-package Moreta grant metadata: `BASED_ON` bases, `IMPLEMENTS`, and
  abstract/final/assignable flags are serialized and restored together with
  component visibility and interface procedure attributes.

## Accumulating

- Additional Z.200 conformance outside the documented subset.
