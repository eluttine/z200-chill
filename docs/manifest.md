# `Chill.toml` Manifest

A z200-chill package is described by a `Chill.toml` next to its sources.

```toml
[package]
name = "hello"

[build]
entry = "src/main.ch"
[dependencies]
lib = "../lib/target/z200c/lib.grt.toml"

[pieces]
counter = "pieces/counter.ch"
```

## `[package]`

- `name` — package name. Optional in `Chill.toml`; defaults to the package directory
  name. Used for grant files and `package!Module!name` qualification.

## `[build]`

- `entry` — the CHILL entry file. It is compiled last, after `sources`. Defaults to
  `src/main.ch`.
- `sources` — additional CHILL source files, compiled in listed order before the
  entry. If omitted, every other `.ch` file in the entry file's directory is
  discovered and compiled in sorted order. Use `sources = []` or an explicit list to
  disable or control discovery. Modules from all files are siblings in the program,
  so `GRANT`/`SEIZE` works across them.
- `backend` — optional default native backend: `"c"` or `"llvm"`. A command-line
  `--backend`/`--llvm` selection overrides it. Without either, 1.0 `compile` uses
  the LLVM backend; use `"c"` or `--backend=c` for the sequential fallback.

```toml
[build]
entry = "src/main.ch"
sources = ["src/library.ch"]
backend = "llvm"
```

## `[pieces]`

Text-reference names for remote piece designators (`REMOTE counter;`). Values are
package-relative paths. Literal designators (`REMOTE "pieces/a.ch";`) do not need an
entry; empty designators resolve to `pieces/<unit-name>.ch`. See
[piecewise.md](piecewise.md).

## Integer widths

Integer widths are not manifest configuration. The compiler fixes signed
two's-complement widths with this invariant:

```text
width(SHORT_INT) <= width(INT) <= width(LONG_INT)
```

| Mode        | Width *n* | Range |
|-------------|-----------|-------|
| `SHORT_INT` | *s*       | −2^(s−1) … 2^(s−1)−1 |
| `INT`       | *i*       | −2^(i−1) … 2^(i−1)−1 |
| `LONG_INT`  | *l*       | −2^(l−1) … 2^(l−1)−1 |

Integer widths are fixed by the compiler: `SHORT_INT` = 16, `INT` = 32,
`LONG_INT` = 64. They are not per-package configuration; all packages in a build share
the same target profile.

## `[dependencies]`

Each key is a dependency name and each value is either a package directory or a
compiled grant file.

```toml
[dependencies]
liblocal = "../liblocal"                         # source-linked dependency
lib = "../lib/target/z200c/lib.grt.toml"         # interface-only dependency
```

- Paths are resolved relative to the depending package's directory.
- A **directory** dependency (or a path to its `Chill.toml`) is loaded recursively and
  its modules are linked into the program. Dependency modules run before the depending
  package's `sources` and `entry`.
- A **grant-file** dependency contributes its exported interface for static checking.
  A grant file produced by `z200c grant` also records its source package directory; in
  that case `run` links the source package. Interface-only grant files remain
  check/build-only, and `run` rejects a seized external name from them.
- Directory dependencies are loaded once; cycles and duplicate package loads are
  detected.
- Exported simple names may repeat across modules/packages. An unqualified `SEIZE name`
  is then ambiguous; use `Module!name` or `package!Module!name`. `GRANT ... TO ...`
  restricts visibility to named friend modules.
- Grant files record each export's module/package names as well as its simple name, so
  duplicate simple names can be emitted and consumed with qualified `SEIZE`.
- Modules are identified by package plus name, so different packages may contain a
  module with the same simple name. An `EXIT ModuleName` still targets the enclosing
  module.
- `z200c check`, `z200c run`, and `z200c grant` all see source-linked dependencies.
  `check`/`grant` additionally resolve `SEIZE` against grant-file dependencies.
- `z200c run` links directory dependencies and grant files with source metadata; it
  rejects a run only when an interface-only external name is actually seized.

## Commands

```sh
z200c check <path>   # parse and mode-check
z200c run <path>     # parse, check, and interpret
z200c grant <path>   # parse, check, and write target/z200c/<package>.grt.toml
```

`z200c build` remains an alias for `z200c grant`.

A single `.ch` file can be checked or run without a manifest:

```sh
z200c check hello.ch
z200c run hello.ch
```

Script mode derives the package name from the file stem and loads only that file. It does
not discover sibling `.ch` files or read dependencies and pieces from a directory
manifest.
