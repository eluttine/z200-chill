# LLVM backend: exception lowering design

Status: **implemented for the sequential subset** (see "Implementation notes" at the
end). This note records the ABI decision and the constraints it places on the LLVM
backend.

## Goal

Support the same exception behavior as the interpreter and the C backend:

- `CAUSE name;` raises `name`.
- A handled action (`action ON (...) ... END;`, including module, procedure, and
  process handlers) catches matching names.
- `ELSE` handles unmatched names; without `ELSE` the exception re-raises.
- Runtime checks (`ASSERT`, `RANGE`, array bounds, integer overflow, division by
  zero, `REF` checks) raise their documented names (`ASSERTFAIL`, `RANGEFAIL`,
  `OVERFLOW`, `EMPTY`, ...).
- A `CAUSE` in a callee propagates through the callee and its callers to the
  nearest handler.

## Options considered

### 1. Explicit status propagation

Every call and checked runtime operation returns or sets a status; generated code
branches to a local handler or returns a failure to its caller.

Problems:

- changes the calling convention (`i32` status plus result), or requires a global
  pending-exception flag,
- every checked runtime call (`z_add`, `z_div`, `z_check_index`, ...) needs a
  post-call branch,
- handlers still need a per-scope dispatch chain,
- the C backend would diverge from the LLVM backend.

This is the long-term direction if native unwinding metadata is needed, but it is
too invasive for the 0.3 preview.

### 2. LLVM `invoke` / `landingpad`

This requires a personality function and proper unwinding tables. The runtime
currently implements exceptions with `setjmp`/`longjmp`, not DWARF/SjLj unwinding,
so this would mean replacing the runtime exception model for both backends.

Deferred.

### 3. Runtime handler bridge (`setjmp`/`longjmp` in generated code)

Generated code calls `_setjmp` on a runtime `ZHandler` and the runtime `z_throw`
performs `longjmp`. This matches the C backend exactly and keeps exception
propagation across procedure calls free: `longjmp` unwinds any number of generated
frames.

Chosen. LLVM IR supports this because:

- `declare i32 @_setjmp(ptr) returns_twice` tells LLVM the call returns twice.
  `_setjmp` skips saving the signal mask. CHILL exceptions are synchronous, so the
  mask cannot change between raise and catch; avoiding the mask save removes a
  syscall from every handled action and keeps handler setup close to C.
- Addressable locals already live in `alloca`s; values needed after a `longjmp` are
  reloaded from memory.
- The handler state is allocated in the function entry block, so a handler inside a
  loop does not grow the stack.

## ABI

Runtime additions (`runtime/z200rt.h`, `runtime/z200rt.c`):

```c
size_t z_handler_size(void);
void   z_handler_init(ZHandler *handler, ZCleanup *cleanup);
void   z_handler_leave(ZHandler *handler);
void  *z_handler_env(ZHandler *handler);
```

`z_handler_init` saves `z_handler_current()` in `handler->prev`, stores the cleanup
mark, and installs `handler` as current. `z_handler_leave` restores the previous
handler.

Generated code for a handled action:

```llvm
%mark  = call ptr @z_cleanup_mark()
call void @z_handler_init(ptr %state, ptr %mark)
%env   = call ptr @z_handler_env(ptr %state)
%sj    = call i32 @_setjmp(ptr %env)
%failed = icmp ne i32 %sj, 0
br i1 %failed, label %caught, label %body

body:
  ; handled action
  call void @z_handler_leave(ptr %state)
  call void @z_cleanup_run(ptr %mark)
  br label %end

caught:
  call void @z_handler_leave(ptr %state)
  %name = call ptr @z_exception_current()
  ; strcmp chain over handler alternatives
  ; ELSE actions, or call void @z_throw(ptr %name) + unreachable

end:
```

`z_throw` and `z_fail` already run `z_cleanup_run` on the installed handler's mark
before `longjmp`, so the exceptional path must not run the mark again.

`CAUSE name;` is a call to `z_throw` followed by `unreachable`.

## Function-level handlers

A module, procedure, or process handler is not an IR `Handled` node; it is stored
in the body table keyed by the module/procedure span. Codegen wraps the function
body in the same handler region, then continues to the normal return path.

Every generated function saves `z_handler_current()` on entry and restores it in
its return block. This prevents a `RETURN` inside a handled action from leaving a
dangling handler pointer installed.

## Handler state allocation

Each function pre-scans its IR body for handler keys:

- the function-level handler key, when a module/procedure handler exists,
- every `Stmt::Handled` key (for a `BEGIN` block, the key is the block span).

For each key the function entry block allocates one dynamic alloca of
`z_handler_size()` bytes. A loop that re-enters a handled action reuses its slot.

## Unsupported for now

- Exception identity is a string, matching the interpreter and C backend.
- A handler with neither `ELSE` nor a matching alternative re-raises.
- `EXCEPTIONS` sets are checked statically by sema; the runtime does not enforce
  them.
- Processes and concurrency remain outside the LLVM backend.

## Implementation notes

- `Stmt::Handled` and function-level module/procedure handlers are supported.
- `CAUSE`, `ASSERT`, `RANGE`, array bounds, integer overflow, division by zero, and
  `REF` checks unwind to the nearest installed handler.
- Covered by `tests/cli.rs` LLVM exception tests: local catch, catch-all/`ELSE`,
  re-raise, runtime `RANGEFAIL`, and propagation from a callee to a caller.
