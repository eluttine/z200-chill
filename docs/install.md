# Installation and packaging

## Requirements

- Linux
- Rust stable toolchain
- `clang` for the default LLVM backend
- a C compiler for the `--backend=c` fallback
- a C linker/runtime toolchain

On Arch Linux:

```sh
sudo pacman -S rust clang gcc
```

On Debian/Ubuntu:

```sh
sudo apt-get install rustc cargo clang gcc
```

## Build from source

```sh
cargo build --release
```

The compiler binary is:

```text
target/release/z200c
```

## Install locally

```sh
cargo install --path .
```

This installs `z200c` into the Cargo binary directory, normally:

```text
~/.cargo/bin/z200c
```

Make sure that directory is on `PATH`.

## Runtime model

The LLVM runtime source and header are shipped with `z200c`:

```text
runtime/z200rt.c
runtime/z200rt.h
```

At compile time the runtime is compiled into a package-local archive under the
program's `target/z200c/` directory. A system-wide runtime installation is not
required and is not part of the 1.0 deployment model.

Generated LLVM code checks the runtime ABI version at startup and rejects mismatched
runtime libraries.

## Backends

Default:

```sh
z200c compile path/to/package
```

Portable C fallback:

```sh
z200c compile --backend=c path/to/package
```

Explicit LLVM selection:

```sh
z200c compile --backend=llvm path/to/package
```

Manifest selection:

```toml
[build]
backend = "llvm"
```

## Toolchain selection

- LLVM compiler: `Z200C_LLVM_CC`, then `CLANG`, then `clang`
- LLVM optimization: `Z200C_LLVM_OPT`, default `-O2`
- LLVM LTO: enabled by default; set `Z200C_LLVM_LTO=0` to disable
- LLVM DWARF line tables: set `Z200C_LLVM_DEBUG=1` to enable (disables LTO)
- C compiler: `Z200C_CC`, then `cc`
- Process stack size: `Z200C_PROCESS_STACK`
- Virtual scheduler time: `Z200C_VIRTUAL_TIME=1`
- Process step bound: `Z200C_MAX_PROCESS_STEPS`
- Step-limit report: `Z200C_STEP_REPORT=1`

## Verification after install

```sh
z200c --version
z200c check examples/hello
z200c run examples/hello
z200c compile examples/hello
z200c compile --backend=c examples/hello
```

## Packaging notes

Packagers should include:

- the `z200c` binary,
- the `runtime/` directory at the location expected by the installed binary,
- `clang` as a runtime dependency for the default backend,
- a C compiler as a runtime dependency for the C fallback.

The compiler currently expects its runtime source relative to the compiler build
layout. A relocatable installed-runtime lookup is future work.
