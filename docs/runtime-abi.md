# LLVM runtime ABI

The LLVM backend links generated objects against `runtime/z200rt.c` and
`runtime/z200rt.h`. This interface is **internal to the compiler/runtime pair**
and is not a stable public API.

## Version

`Z200_RUNTIME_ABI_VERSION` is defined in `runtime/z200rt.h` and exposed at runtime
through `z_runtime_abi_version()`.

Generated LLVM `main` checks the runtime version before running module bodies and
fails with `ABIFAIL: LLVM runtime ABI version mismatch` if the linked runtime and
backend disagree.

## Supported entry points

Only entry points emitted by the LLVM backend are supported for generated
programs. These include:

- runtime lifecycle and scheduling,
- process, event, signal, buffer, timer, region, and task helpers,
- text, bit-string, powerset, association, and access helpers,
- cleanup and reference-counted string helpers,
- scalar overflow, range, index, and null checks.

Other symbols in `z200rt.c` are implementation details.

## Packaging expectations

- The runtime source/header are distributed with `z200c`.
- `z200c compile --backend=llvm` compiles them into a package-local runtime archive.
- The runtime is not currently installed as a system library.
- Any ABI change must bump `Z200_RUNTIME_ABI_VERSION` and update
  `RUNTIME_ABI_VERSION` in `src/llvm_backend.rs`.
