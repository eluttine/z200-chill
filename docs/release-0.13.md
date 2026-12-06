# 0.13 development plan

Status: **complete**. Release checklist: [release-0.13.0.md](release-0.13.0.md).

Branch: `0.13-dev`

Release focus: **association and file model hardening**.

## Goals

1. [x] Association attribute correctness.
2. Deferred: more complete file/access diagnostics.
3. Deferred: further optimizer/performance coverage.
4. Deferred: deeper moreta visibility/interface validation.

## Completed

- `READABLE` and `WRITEABLE` association attributes now reflect host-file read/write
  access instead of merely file existence.
- Added a regression covering a readable, non-writable association in both the
  interpreter and LLVM backend.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, external finite/bounded examples, and
`examples/pipeline`.
