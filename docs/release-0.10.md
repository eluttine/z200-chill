# 0.10 development plan

Status: **complete**. Release checklist: [release-0.10.0.md](release-0.10.0.md).

Branch: `0.10-dev`

Release focus: **runtime robustness and diagnostics**.

## Goals

1. Process stack overflow diagnostics.
2. Continue observability improvements.
3. Moreta visibility/interface work if time permits.
4. Association/file model work if time permits.

## Completed

- Process stacks now use an `mmap` mapping with a guard page.
- A `SIGSEGV`/`SIGBUS` handler on an alternate signal stack reports
  `STACKOVERFLOW: process stack overflow`.
- Normal SIGSEGV/SIGBUS faults report `SIGNAL: segmentation fault`.
- Added stack-overflow regression coverage with `Z200C_PROCESS_STACK=16384`.

## Deferred

1. Moreta visibility/interface completeness.
2. Association/file model completeness.
3. Further optimizer/performance coverage.

## Verification baseline

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

Plus all `run_ok`, `run_fail`, external finite/bounded examples, and
`examples/pipeline`.
