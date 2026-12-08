# 1.0 release plan

Branch: `1.0-dev`

Status: **release candidate**.

Release focus: **stable supported-subset release**.

## Breaking changes

1. LLVM becomes the default `compile` backend.
2. Grant-file schema reset to 1 and frozen.

## 1.0 guarantees

- Interpreter is the semantic reference.
- LLVM is the default native backend.
- C remains supported via `--backend=c`.
- LLVM runtime ABI generation 1 is frozen for the package-local deployment model.
- Grant-file schema 1 is frozen.
- Conformance is defined by `docs/conformance.md` and the fixture gate.

## Verification gate

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus:

- all `run_ok` fixtures under interpreter and LLVM;
- all `run_fail` diagnostics;
- external corrected examples compile and finite/bounded variants run;
- `examples/pipeline`;
- default-backend and schema freeze tests.
