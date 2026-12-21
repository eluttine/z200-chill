# Moreta visibility and interface design

Status: **updated for 1.17**.

`z200c` implements the public/internal/private moreta component visibility model
and the interface validation rules described here.

## Implemented model

- Components granted by a module-mode spec are public; a body-only component is
  private even if its name appears in a body `GRANT`.
- Spec components not granted are internal.
- Components present only in the body are private.
- External access requires a public component.
- The defining module can access public, internal, and private components.
- Inheritance copies components with their visibility. Internal base components are
  accessible in derived bodies (including across modules), while private base
  components and qualified aliases remain hidden in derived bodies.
- Private inherited fields, methods, and mode components are rejected in derived
  bodies; private base methods cannot be reached through `SELF` or base-mode calls.
- Base-mode calls (`Base!Proc(...)`) check component visibility in the current mode.
- `IMPLEMENTS` requires public components with matching signatures or structurally
  equivalent mode components. Inherited interface components participate in the
  match, and interface implementation relations participate in successor/base
  visibility paths.
- Procedure component matching checks parameter modes and passing attributes, result
  modes, exception lists, and component attributes; structural mode-equivalence
  matching covers structures, arrays, multidimensional arrays, sets, references, and
  rows.
- Interface procedure components must be `INCOMPLETE` and must not be
  `REIMPLEMENT`; an interface cannot use `IMPLEMENTS`.
- A mode with incomplete components must be `ABSTRACT`; `FINAL` modes cannot contain
  incomplete components, and a mode cannot be both `ABSTRACT` and `ASSIGNABLE`.
- `REIMPLEMENT` procedures must be public, cannot be constructors/destructors, and
  require a matching public procedure component in an immediate base mode; they
  cannot reimplement a `FINAL` base procedure.
- `FINAL` procedure components cannot be private and cannot be overridden or
  reimplemented in derived modes.
- Procedure components with `PRE`/`POST` assertions must be public.
- Grant files preserve component visibility (`public`/`internal`/`private`) and
  procedure component flags (`INCOMPLETE`, `REIMPLEMENT`, `FINAL`, assertions) using
  backward-compatible optional fields within schema 1.

## Remaining limits

- Dynamic dispatch remains static by the object's declared module mode.
- Full cross-package inheritance metadata (`BASED_ON` bases, abstract/final/
  assignable flags) is not serialized in grant schema 1; component visibility and
  interface procedure flags are preserved.
- External interfaces keep the documented grant/interface subset rather than the
  full Z.200 visibility graph.

## Verification

Coverage includes:

- spec/body public/internal/private matching and body-only private components,
- inherited internal visibility across modules and private field/method/mode hiding,
- interface inheritance, multiple interface bases, and structural mode equivalence,
- interface `INCOMPLETE` requirements and `REIMPLEMENT` rejection,
- abstract/incomplete/final/assignable consistency,
- final-procedure reimplementation and visibility rejection,
- reimplementation base matching and base-mode call visibility,
- grant round-trips preserving component visibility and procedure flags.

Interpreter and LLVM behaviour remains aligned because these rules are enforced in
the shared frontend/mode phase; both backends consume the resolved component layout.
