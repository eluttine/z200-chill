# LLVM backend: module modes and moreta dispatch design

Status: **phases 1-2 mostly implemented**. Static and heap module-body objects,
inheritance, initializers, constructors, destructors, methods, `SELF`, nested
mode components, and invariants are lowered by the LLVM backend. Base-mode calls
and region/task modes remain. The interpreter and C
backend remain the semantic references.

## Current state

The LLVM backend rejects module modes at the type level:

- `llvm_type(Type::Moreta(_))` returns `mode ... is not supported yet`,
- `ir::Expr::MethodCall` and `ir::Expr::BaseCall` are unsupported expressions,
- object constructors in declarations are ignored,
- top-level `SYNMODE`/`NEWMODE` program units are rejected outright.

The interpreter already implements the whole supported moreta subset, including
inheritance, constructors, destructors, invariants, `SELF`, and base calls.

## Scope

### Phase 1: static module-body objects

- `NEWMODE Name = MODULE BODY ... END;` and `MODULE SPEC`/`BODY` pairs
  (normalization already merges them).
- Variable components and procedure components.
- Static method dispatch by the object's declared mode:
  `object.Method(args)`, value-returning and non-value methods.
- Component initializers, `CONSTR`, `DESTR`.
- Invariants (`INVARIANT expr`), raising `INVFAIL`.
- `SELF` field access and sibling method calls.
- Single and multiple `BASED_ON` inheritance using the already-flattened
  `MoretaMode.components` order.
- Module-level mode objects and their execution order.

### Phase 2

- `ASSIGNABLE` whole-object assignment.
- Nested mode components (`Mode!Component`) and `IMPLEMENTS` checks beyond what
  normalization already enforces. **Implemented**.
- `ALLOCATE` / `GETSTACK` / `TERMINATE` object lifetime. **Implemented**;
  `GETSTACK` aliases `ALLOCATE`, matching the interpreter.
- `Base!Method(...)` calls. **Implemented**, including refreshing the caller's
  component copy after the base call.

### Phase 3 (deferred)

- `REGION` and `TASK` object locking, task workers, and call queues. These need
  the concurrency runtime, which the LLVM backend does not have.

`INTERFACE` modes are compile-time only once implemented; declaring an object of
an abstract interface remains rejected by sema.

## Object representation

Add `LlvmType::Moreta(ModeId)` and emit one structure per mode:

```llvm
%moreta.<id> = type { <component fields...> }
```

Only variable components occupy storage. Procedure and mode components are
compile-time members.

Layout is **base-first**, matching `MoretaMode.components`:

1. all components of each base, recursively, in base declaration order,
2. then the mode's own components,
3. same-named derived components override the inherited slot.

This guarantees that a derived layout starts with its base layouts, so a method
compiled against a base mode can be called with a derived object pointer. Base
methods must be generated against their defining mode's layout, never the
derived layout.

Object locations (`DCL obj Mode`, mode components, arrays of objects once
supported) store an inline `%moreta.<id>`. Object-to-object assignment is a
field-wise ownership-aware copy, and only allowed for `ASSIGNABLE` modes.

Heap objects (`ALLOCATE`) are deferred; when added they can use the same layout
with a runtime allocation helper.

## Method ABI

Generate one LLVM function per procedure component:

```llvm
define internal <result> @moreta_<mode-id>_<proc>(ptr %self, <params...>)
```

- `self` points at the object layout for the **defining** mode.
- Scalar parameters and results keep the existing procedure ABI.
- Owned parameters/results (strings, arrays, structures, text, powersets) reuse
  the existing pointer/result-buffer conventions.
- Method symbols include the mode id so derived modes with same-named methods do
  not collide.

### Method body lowering

To match interpreter semantics (methods run on a copy and commit on success):

1. Allocate one local for each variable component in the defining mode's
   flattened layout.
2. Load each component from `self` into its local.
3. Run the method body with component names resolving to those locals and
   `SELF` resolving to the object pointer.
4. On normal completion only, store the locals back into `self`.
5. Run before/after invariant checks in the caller wrapper.

If the body raises, the stores are skipped, matching the interpreter's
copy-in/copy-out behavior. Nested `SELF.Method(...)` calls currently operate on
the same object; the interpreter works on a temporary copy. The difference only
matters when a nested call raises after mutating components. Phase 1 documents
this deviation; a later pass can add a per-call temporary object if tests
require exact behavior.

## Calls

`ir::Expr::MethodCall` carries `object`, optional `deref`, `proc_span`, arguments,
passing modes, OUT/INOUT targets, and result mode.

Lowering:

1. Resolve the object's `Type::Moreta(id)` from the location/expression type.
2. Look up the procedure component with `ModeTable::moreta_proc_inherited`.
3. Evaluate parameters using the existing call machinery.
4. Pass the object location pointer as `%self`.
5. Use the component's `span` to find the lowered method body.

`Base!Method(object, ...)` resolves the component against the named base mode and
passes the same object pointer, relying on prefix-compatible layout.

## Construction and destruction

For a declaration with initializers:

1. Zero-initialize the object.
2. Initialize components base-first in declaration order, using each component's
   initializer or default value.
3. Run `CONSTR` if present.
4. Check invariants.

Destructors run at scope exit through the existing cleanup stack. For static
objects that means registering a `z200_drop_moreta_<id>` cleanup function on
entry.

`DCL x M(args)` and `ALLOCATE(M, (args))` share the constructor path; `ALLOCATE`
is deferred to phase 2.

## Invariants

Generate an internal `@moreta_<id>_invariant(ptr %self)` function that evaluates
the flattened invariant expression against component fields.

- Called after construction.
- Called before entering and after committing a method call.
- Failure calls `z_fail("INVFAIL", ...)`, so handlers can catch it.

Invariant expressions may be inherited; normalization already combines spec/body
and inherited invariants.

## Top-level mode units

Remove the blanket `program.mode_declarations` rejection for non-`Moreta` type
definitions once moreta is supported.

Top-level `SYNMODE`/`NEWMODE` module-mode definitions are emitted as types and
methods. Executing top-level object declarations remains out of scope.

For top-level module-mode objects (future):

- emit storage in a `run_mode_<n>` function analogous to `run_module_<n>`,
- execute them in program order from `main`,
- register their destructors,
- keep unsupported region/task modes as explicit diagnostics.

## Ownership and cleanup

- Object fields reuse existing per-type cleanup (`z_string_drop_slot`,
  `z_text_drop_slot`, `z_ps_drop_slot`, structure/array drop functions).
- Generate one drop function per moreta mode that walks its flattened fields.
- `ASSIGNABLE` copy uses field-wise assignment, not `memcpy`, when fields own
  storage.
- Do not drop objects that contain a task worker until task support exists.

## Visibility and specs

Visibility is compile-time only. Normalization already:

- merges SPEC/BODY pairs,
- flattens base components,
- tracks `inherited_private`,
- records public/internal components.

Codegen should use the flattened component list and needs no extra visibility
logic. External access is already checked by sema against grant interfaces.

## Diagnostics

Keep explicit errors for:

- `REGION`/`TASK` objects and method calls (needs concurrency),
- generics over module modes,
- heap-allocated objects (`ALLOCATE`) until phase 2,
- nested mode components until phase 2.

Errors must name the backend and the construct, consistent with existing LLVM
diagnostics.

## Test plan

Phase 1 fixtures to port to LLVM CLI tests:

```
moreta_modes.ch
moreta_methods.ch
moreta_full.ch
moreta_spec.ch
moreta_inheritance.ch
moreta_base_init.ch
moreta_invariants.ch
moreta_self_ctors.ch
moreta_lifecycle_inheritance.ch
moreta_mode_components.ch
assignable_module_mode.ch
parameter_passing.ch
```

Also:

- `examples/pipeline` and `examples/showcase`, currently blocked by module-mode
  objects,
- a multi-module package with a granted module mode used through `SEIZE`,
- a constructor/destructor cleanup test under `Z200C_RC_STATS=1`,
- an invariant failure caught by `ON (INVFAIL)`.

Phase 2 adds base calls, assignable copy, and `ALLOCATE` tests.

## Risks

- Copy-in/copy-out versus direct mutation: choose copy-in/copy-out to match the
  interpreter; nested `SELF` behavior is the known edge.
- Layout compatibility across inheritance: requires strict base-first flattening
  and base-mode method generation.
- Constructors that take owned parameters and destructors that free owned fields
  need care with cleanup ordering.
- Region/task modes will remain unsupported until the LLVM backend has a
  concurrency model.
