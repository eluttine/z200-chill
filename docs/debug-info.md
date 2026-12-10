# LLVM debug information

`z200c compile --backend=llvm` can emit DWARF line-table metadata for CHILL
source locations.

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
- `!dbg` attachments on generated instructions.

The compiler passes `-g` to `clang` when debug metadata is enabled. LTO remains
enabled by default; disable it with `Z200C_LLVM_LTO=0` when debugging LTO itself.

## Verification

The regression test `llvm_emits_debug_line_tables` uses `readelf
--debug-dump=decodedline` when available and checks that the generated binary
contains a line table referencing the CHILL source file.

## Current limitations

- Debug info is line-table oriented; variable/type debug metadata is not emitted.
- Subprogram names are derived from generated LLVM symbols (`module_0`, process,
  moreta, task, and procedure names), not full CHILL source names.
- Variable/type debug metadata is not emitted.
- Multiple source files are represented through lexical-block file scopes.
- Runtime helper frames are not represented as CHILL call frames.
