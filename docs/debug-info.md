# LLVM debug information

`z200c compile --backend=llvm` can emit DWARF debug metadata for CHILL source
locations and scalar local variables.

Enable it with:

```sh
Z200C_LLVM_DEBUG=1 z200c compile path/to/package
```

`Z200C_LLVM_DEBUG=0` disables it. It is opt-in because it increases binary size
and compilation work.

## What is emitted

- a DWARF compile unit,
- one subprogram per generated LLVM function,
- `DILocation` entries for each `z_set_location` source position,
- a lexical-block file scope if a function references more than one source file,
- `!dbg` attachments on generated instructions,
- `DILocalVariable` entries and `llvm.dbg.declare` for scalar local variables
  (`SHORT_INT`/`INT`/`LONG_INT`, `FLOAT`, `BOOL`).

The compiler passes `-g` to `clang` when debug metadata is enabled. Link-time
optimization is disabled automatically for debug builds; clang's LTO path is not
reliable with the generated metadata on all programs. `Z200C_LLVM_LTO` still
controls non-debug builds.

## Verification

The regression test `llvm_emits_debug_line_tables` uses `readelf
--debug-dump=decodedline` and `--debug-dump=info` when available. It checks the
line table, subprogram names, and a scalar local variable.

## Variables

Scalar local declarations emit DWARF basic types and `DILocalVariable` entries.
The declaration's source line and the enclosing function's file are used. Values
are described with `llvm.dbg.declare`, so debuggers can resolve them by name.

## Current limitations

- Variable metadata covers scalar declarations inside procedures, processes,
  tasks, and moreta methods. Module-level `DCL` globals and composite modes
  (arrays, records, text, powersets) are not yet described.
- Subprogram names are derived from generated LLVM symbols (`module_0`, process,
  moreta, task, and procedure names), not full CHILL source names.
- Multiple source files are represented through lexical-block file scopes.
- Runtime helper frames are not represented as CHILL call frames.
