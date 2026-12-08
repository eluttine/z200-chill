# Default backend policy

Status: **decision for the 1.0 boundary**.

During `0.x`, `z200c compile` defaults to the C backend. LLVM is opt-in through
`--backend=llvm`, `--llvm`, or `[build] backend = "llvm"`.

At the 1.0 boundary, the intended default changes to the **LLVM backend**:

- `z200c compile` will select LLVM by default;
- `z200c compile --backend=c` remains the explicit portable fallback;
- `--llvm` remains a compatibility alias;
- the manifest `[build] backend` setting continues to override the default.

## Rationale

The LLVM backend covers the broad native language subset, including moreta objects
and cooperative concurrency. The C backend is intentionally sequential and cannot
compile the same programs. A 1.0 default that rejects major supported language
features would be a poor user experience.

Because the project has no compatibility burden from earlier users, the default can
change without a long deprecation cycle.

## Conditions for the switch

The default must not change until all of these are true:

1. LLVM conformance is the release gate, not a preview gate.
2. The runtime ABI policy in [runtime-abi.md](runtime-abi.md) is frozen.
3. Missing `clang` produces a clear diagnostic.
4. Package-local runtime linking is documented and tested.
5. Source locations and stack-overflow diagnostics work in optimized builds.
6. External finite/bounded examples and `examples/pipeline` pass at `-O2`.
7. The C backend remains available and tested as the explicit fallback.

## C backend after 1.0

The C backend remains supported as:

- a portable sequential native target,
- a bootstrap/fallback path,
- a way to build programs that do not need moreta or concurrency.

It is not required to grow moreta/concurrency features.

## Compiler selection rules

Proposed final rule:

```text
CLI --backend / --llvm
  > Chill.toml [build] backend
  > compiler default
```

At 1.0 the compiler default becomes `llvm`. During 0.x it remains `c`.

No silent fallback is allowed: if LLVM is selected and `clang` is unavailable, the
compiler must fail clearly rather than silently producing a C-backend binary with
different language support.
