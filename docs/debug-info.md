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
  (`SHORT_INT`/`INT`/`LONG_INT`, `FLOAT`, `BOOL`),
- `DIGlobalVariableExpression` entries for scalar module-level globals,
- `DILocalVariable` entries for scalar procedure, process, and moreta parameters,
- `DICompositeType` array types for arrays of scalar elements or records,
  including one `DISubrange` per dimension for multidimensional arrays,
- `DICompositeType` structure types with `DIDerivedType` members for records with
  scalar fields and nested record fields,
- named opaque structure types for `TEXT`, `POWERSET`, `ASSOCIATION`, `ACCESS`,
  `EVENT`, `BUFFER`, `BITS`, `SLICE`, and moreta values.

The compiler passes `-g` to `clang` when debug metadata is enabled. Link-time
optimization is disabled automatically for debug builds; clang's LTO path is not
reliable with the generated metadata on all programs. `Z200C_LLVM_LTO` still
controls non-debug builds.

## Verification

The regression test `llvm_emits_debug_line_tables` uses `readelf
--debug-dump=decodedline` and `--debug-dump=info` when available. It checks the
line table, subprogram names, and a scalar local variable.

## Variables

Scalar declarations emit DWARF basic types. Procedure/process/task/moreta locals
and scalar parameters use `DILocalVariable` and `llvm.dbg.declare`; module-level
globals use `DIGlobalVariableExpression` in the compile unit's `globals` list.
Each entry records its declaration line and source file. Parameters are described
as variables rather than with `DW_AT_location` argument indices.

## Current limitations

- Variable metadata covers scalar locals/globals/parameters, arrays of scalars or
  records (including multidimensional arrays), records with scalar or
  nested-record fields, and named opaque types for text, powersets, associations,
  access, events, buffers, bits, slices, and moreta values. Opaque types have no
  members yet; known runtime layouts carry a byte size, while moreta values
  remain unsized.
- Subprogram names are derived from generated LLVM symbols (`module_0`, process,
  moreta, task, and procedure names), not full CHILL source names.
- Multiple source files are represented through lexical-block file scopes.
- Runtime helper frames are not represented as CHILL call frames.
