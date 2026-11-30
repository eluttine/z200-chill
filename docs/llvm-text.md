# LLVM backend: text locations design

Status: **narrow and wide text implemented**. `TEXT(n)` and `WTEXT(n)` storage,
cleanup, assignment, structure fields, conversion to character strings,
`WRITETEXT`, `READTEXT`, explicit and indexed transfers, text index attributes,
editing codes, and io-control codes work. The LLVM backend also supports string
values (`CHARS`, `CHARS(n) VARYING`, `WCHARS`, `WBOUNDED...`) and
`WRITE`/`WRITELINE`.

`WTEXT` shares the UTF-8-backed runtime. Assignment length checks, writing,
padding widths, and text indices are code-point aware. Non-ASCII read
conversions and some editing/IO codes still operate on UTF-8 bytes.

## What must be supported

`Type::Text` carries four pieces of information:

```rust
Text {
    length: usize,
    wide: bool,
    indexed: bool,
    index: Option<ArrayDimension>,
}
```

The interpreter already drives the runtime text API. The C backend lowers text
locations as a `ZText` value plus calls into `runtime/z200rt.c`. The LLVM backend
should reuse the same runtime rather than reimplement formatting.

Runtime `ZText` layout (`runtime/z200rt.h`):

```c
typedef struct {
    char *record;
    const char **record_alias;
    size_t len;
    int64_t index;
    ZAccess embedded_access;
    ZAccess *access;
} ZText;
```

Related operations already available:

- `z_text_assign(&target, string, limit)`
- `z_text_assign_value(&target, text)`
- `z_text_drop(&text)`
- `z_text_view(&text)`
- `z_text_usage(&text)`
- `z_text_begin_write` / `z_text_write_*_format` / `z_text_end_write`
- `z_text_begin_read`
- `z_text_connect` / `z_disconnect_text`
- `z_text_get_access` / `z_text_set_access`
- `z_text_get_record` / `z_text_set_record`

## Representation

Add `LlvmType::Text` and emit the struct type once:

```llvm
%ZText = type { ptr, ptr, i64, i64, %ZAccess, ptr }
```

`%ZAccess` must match the runtime `ZAccess` layout. If matching the full embedded
access is too brittle, the alternative is to allocate `ZText` with
`z_text_size()` and treat it as an opaque `i8` buffer, like handler state. That
keeps the LLVM type independent of the runtime struct layout but prevents
loading fields directly.

Recommended: opaque buffer plus runtime accessors. Only `z_text_*` functions ever
inspect the struct, and the backend never needs field loads. This mirrors the
handler-state approach and survives runtime layout changes.

### Values vs locations

`ZText` is a location mode: copies must call `z_text_assign_value`, not a plain
`store`. It therefore needs:

- `type_owns(Text) == true`,
- a cleanup registration using `z_text_drop` on the location,
- assignments routed through `z_text_assign_value` or `z_text_assign`,
- conversions to `CHARS` via `z_text_view`.

## Lowering plan

1. **Defaults and storage**
   - Zero-initialize the opaque text buffer.
   - Push `z_text_drop` on the cleanup stack for locals, globals, structure
     fields, and array elements that contain text.
   - Disconnected text with no record behaves as an empty view.

2. **Assignment and conversion**
   - String → text: `z_text_assign(slot, value, length)`.
   - Text → text: `z_text_assign_value(target, source)`.
   - Text → string: `z_text_view(slot)`.
   - `USAGE` and `OUTOFFILE`: `z_text_usage` / `z_text_out_of_file`.

3. **`WRITETEXT` / `READTEXT`**
   - Emit `z_text_begin_write`, one call per format item
     (`z_text_write`, `z_text_write_int_format`, ...), then `z_text_end_write`.
   - Reuse the IR `FormatOp` list; the C backend already maps each op.
   - `READTEXT` uses `z_text_begin_read` and then assigns the record to the
     requested locations.
   - Explicit index arguments and indexed text modes use
     `z_text_begin_write(text, has_index, index, low, high, limit)`.

4. **Text index attributes**
   - `TYPE(t):INDEX`, `GETTEXTINDEX`, and `SETTEXTINDEX` map to `text.index`
     through runtime getters/setters. Add `z_text_get_index` and
     `z_text_set_index` if direct field access is not used.

5. **Connections**
   - Text associations (`ASSOCIATE`, `CONNECT`, `DISCONNECT`,
     `GETTEXTACCESS`, `SETTEXTACCESS`) are deferred until the LLVM backend
     supports associations. Disconnected in-memory text comes first.

6. **Wide text**
   - `WTEXT(n)` is mapped to the same `%ZText` runtime representation as narrow
     text. Assignment, writing, padding widths, and indices are UTF-8 code-point
     aware; read conversions still use byte offsets.

## Order of work

1. `TEXT(n)` storage, cleanup, assignment, and `z_text_view` conversion.
   **Implemented**: `%ZText` storage, `z_text_drop_slot` cleanup, string and
   text-to-text assignment, structure fields, global teardown, and `z_text_view`
   conversion for output.
2. `WRITETEXT` with string and integer format items.
   **Implemented**: literal text plus integer, binary/octal/hex, boolean,
   character, string, and float conversions; fixed and `V` widths; `TEXT(n)`
   and `CHARS` targets. Editing and io-control codes still report a diagnostic.
3. `READTEXT` and text indexing.
   **Implemented**: literal and converted reads into integer, boolean,
   character, string, and float targets; explicit indices; `GETTEXTINDEX` /
   `SETTEXTINDEX`; text equality.
4. Indexed text modes. **Implemented** for explicit-index transfers.
   **Editing and io-control codes are also implemented** for both read and
   write.
5. Associations. **Implemented** for narrow text: `CONNECT`/`DISCONNECT`,
   `GETUSAGE`, `OUTOFFILE`, `GETTEXTACCESS`/`SETTEXTACCESS`, and
   `GETTEXTRECORD`/`SETTEXTRECORD`.
6. Wide text. **Implemented** through the shared UTF-8 text runtime, including
   code-point-aware assignment, writing, padding widths, and indices. Non-ASCII
   read conversions remain future work.

## Tests

- `TEXT(10)` assignment from `CHARS`, `WRITETEXT` with format codes, and
  `USAGE`.
- Text in structures and arrays, including cleanup (`Z200C_RC_STATS=1`).
- Indexed text with explicit indices.
- `WTEXT` assignment, formatting, indexing, and `GETTEXTINDEX` /
  `SETTEXTINDEX`.
- Unsupported association constructs producing a clear diagnostic.

## Constraints

- Reuse `runtime/z200rt.c`; do not duplicate formatting in the backend.
- Keep the C backend as the reference for behavior.
- Add one CLI test per slice; do not land partial text support without a
  diagnostic for the remaining constructs.
