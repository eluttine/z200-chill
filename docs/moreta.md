# z200-chill moreta subset

Status: **intentionally narrow**. This document pins down the module-mode subset that
`z200c` implements today and the semantics that are project choices rather than
Z.200 requirements.

## Supported

- `NEWMODE Name = MODULE BODY ... END;`
- `NEWMODE Name = INTERFACE ... END;` as an abstract interface/base mode
- `NEWMODE Name = REGION SPEC/BODY ... END;` with per-object mutual exclusion on
  component method calls
- `NEWMODE Name = TASK SPEC/BODY ... END;` with a per-object task worker processing
  queued component procedure calls asynchronously; direct field access is serialized
  with the task worker, and `TERMINATE` stops an allocated task worker
- paired `MODULE SPEC` / `MODULE BODY` definitions with the same name,
- variable components,
- procedure components and static method calls `object.Method(...)`,
- value-returning methods in expressions and non-value methods as call actions,
- component `DCL ... INIT := ...` evaluation,
- `SELF` field access (`SELF.field`) and sibling method calls (`SELF.Method(...)`),
- constructors (`CONSTR`) and destructors (`DESTR`),
- constructor arguments in declarations (`DCL x M (args);`) and `ALLOCATE(M, (args))`,
- nested mode components (`NEWMODE`/`SYNMODE` inside a module body) accessed by
  simple name inside the body and as `Mode!Component` outside it,
- `BASED_ON` single or multiple module-mode inheritance,
- `IMPLEMENTS interface-mode ...` with component/signature matching against the
  interface, including variables, procedures, and mode components,
- `ABSTRACT` and `FINAL` mode attributes,
- `ASSIGNABLE` module modes with whole-object assignment,
- public/internal/private component visibility derived from spec `GRANT`
  statements and spec/body membership,
- `INCOMPLETE`, `REIMPLEMENT`, and `FINAL` procedure component attributes,
- `INVARIANT boolean-expression` at the end of a mode body.

## Object semantics

- A declared module-mode object owns independent component values.
- Module-mode objects are **not assignable by default**. `ASSIGNABLE` module modes
  support whole-object assignment; region and task modes remain non-assignable.
- Components granted by a module-mode spec are public. Spec components that are not
  granted are internal. Components present only in the body are private, even if
  named by a body `GRANT`.
- External access requires a public component. The defining module can access public,
  internal, and private components.
- Inheritance copies components with their visibility. Internal base components remain
  accessible to derived-mode bodies (including across modules); private base
  components, methods, and mode aliases are stored but hidden in derived bodies.
- `IMPLEMENTS` requires public components with matching signatures or structurally
  equivalent mode components; inherited interface components participate in matching.
- Interface procedure components must be `INCOMPLETE` and cannot be `REIMPLEMENT`.
  Modes containing incomplete components must be `ABSTRACT`; `FINAL` modes cannot be
  incomplete, and `FINAL` procedures cannot be private or reimplemented.
- `REIMPLEMENT` procedures must be public, target a matching public base procedure,
  and cannot reimplement constructors/destructors or the wrong base signature.
  Procedure components with `PRE`/`POST` assertions must be public.
- Moreta modes can appear in grant interfaces with their component visibility,
  interface kind, and `IMPLEMENTS` links.
- Objects are initialized when their declaration is executed.
- Initialization order is base components first, then derived components, in
  declaration order.
- Method calls copy component values into a temporary method scope, execute, and write
  mutated component values back to the object on success.
- Method calls are statically dispatched by the object's declared module mode.
- `SELF` refers to the current object inside a component procedure. Nested
  `SELF.Method(...)` calls operate on a temporary copy and copy component changes
  back before the outer method continues.

## Specs and inheritance

- A matching spec/body pair is merged during normalization. Body components override
  same-named spec components.
- Every spec procedure component must have a matching body procedure component.
- A spec without a body is abstract: declaring an object of that mode is rejected.
- `BASED_ON` inherits base components except constructors and destructors; derived
  same-named components override inherited ones.
- Base component initializers run before derived initializers.
- Spec and body invariants are combined with `AND`; inherited invariants are checked
  with derived invariants.

## Constructors and destructors

- A module mode may define at most one `CONSTR` and one `DESTR` component.
- Constructors may take `IN` parameters and must not return a value.
- Destructors take no parameters and must not return a value.
- Component initializers run in textual order, then the constructor, then invariants.
- Constructors run for declared objects and for `ALLOCATE` / `GETSTACK` calls with
  constructor arguments.
- Destructors run when `TERMINATE` ends an allocated module-mode location.
- Statically declared module/region/task objects run their destructor when their
  enclosing module, procedure, block, or process scope ends. Static task objects also
  request worker shutdown at that point.

## Invariants

- Invariants are checked after object initialization (including constructors) and
  before/after every method call.
- Failure raises the catchable `INVFAIL` exception.
- Invariants are also checked around constructor/destructor calls through the normal
  method-call path.

## Grant interfaces

- Moreta modes are encoded in grant files with their variable, procedure, and mode
  components, public/internal visibility, interface kind, and `IMPLEMENTS` links.
- Exported variables and procedure signatures may reference moreta modes
  symbolically.
- Nested mode components keep their qualified `Mode!Component` path in mode symbols
  and grant files, e.g. `package!Module!Holder!Point`.

Interface inheritance through `BASED_ON` is supported for `IMPLEMENTS` matching:
inherited interface components are included in the required component set, including
multiple interface bases. Mode components are matched by name and structural
equivalence (fields, nested structures, and arrays), so implementation-local mode
declarations can satisfy interface mode requirements.

## Not implemented

- dynamic dispatch rules beyond the documented static dispatch model;
- cross-package `BASED_ON`/abstract/final/assignable metadata beyond the grant-file
  component visibility and procedure attributes preserved in schema 1.

These exclusions are deliberate and tracked in the conformance notes.
