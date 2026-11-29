# 0.3 development plan

Branch: `0.3-dev`

## Goals

1. LLVM exceptions and handlers.
2. LLVM `TEXT` locations and formatting.
3. LLVM module/package linking and `GRANT`/`SEIZE`.
4. Native base-mode and moreta dispatch in LLVM.
5. Finish the concurrent region workload semantics.
6. Performance and debug metadata after the feature surface stabilizes.

## Immediate known issue

`corrected/all-examples.ch` still fails immediately with:

```text
use of undefined value `Stack`
```

A finite reproduction with both `MainProgram4` and `MainProgram5` present fails
similarly. Removing either main program allows the other to run indefinitely.

Debugging shows:

- `RegionStackWithTopMode2` object creation initializes inherited `Stack` to
  `Ref(None)`,
- by the first region method call on that object, the component is `Undefined`,
- no method-state commit changed `Stack` from `Ref(None)` to `Undefined`.

The next investigation is the lifetime/ownership of inherited object state between
object creation and the first method call when both region workloads are present.

## Constraints

- C backend remains the default and must not grow moreta/concurrency features.
- Interpreter remains the semantic reference.
- Add focused regression tests for every fix.
