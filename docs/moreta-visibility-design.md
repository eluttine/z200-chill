# Moreta visibility and interface design

Status: **1.0 scope decision**.

`z200c` implements a deliberately narrow moreta visibility model. This note defines
what 1.0 will freeze, what remains unsupported, and how future extension should
proceed.

## Current model

- Components granted by a module-mode spec are public.
- Spec components not granted are internal.
- Components present only in the body are private.
- External access requires a public component.
- The defining module can access public, internal, and private components.
- Inheritance copies components with their visibility.
- Internal base components are accessible to derived bodies.
- Private base components are stored but not name-visible in derived bodies.
- `IMPLEMENTS` requires a public component with a matching mode/signature.
- Interface mode components are matched by leaf name and structural equivalence.
- Inherited interface components participate in `IMPLEMENTS` matching.

## 1.0 decision

Freeze the current public/internal/private model for 1.0.

1.0 does **not** claim complete Z.200 moreta visibility. In particular:

- no additional visibility classes beyond public/internal/private;
- no deeper inherited-visibility remapping;
- no full interface refinement rules beyond exact component/signature matching and
  structural mode-component matching;
- no dynamic dispatch rules beyond the documented static dispatch model;
- no cross-package visibility rules beyond the documented grant/interface subset.

These are explicit non-goals, not bugs.

## Rationale

The current model is simple, testable, and matches the implemented language subset.
Expanding moreta visibility without a complete design would risk breaking the
declarative grant model and the LLVM/C backend split. The project should preserve a
clear conformance boundary instead of approximating Z.200 visibility rules.

## Verification

Current coverage includes:

- spec/body public interface matching,
- private/interface component rejection fixtures,
- inherited private component behaviour,
- interface inheritance and multiple interface bases,
- structurally equivalent mode components,
- incompatible mode-component rejection.

## Future extension

If deeper moreta visibility is implemented later:

- it must be designed as a separate visibility phase,
- it must specify external grant-file effects,
- it must keep interpreter and LLVM behaviour aligned,
- it must add positive and negative fixtures for each rule,
- it must not change existing programs silently.
