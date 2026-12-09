# 1.0.2 release checklist

Release focus: CI and post-1.0 roadmap maintenance.

## Scope

- [x] CI installs clang.
- [x] CI runs default LLVM, C fallback, and interpreter smoke commands.
- [x] TODO updated for post-1.0 work.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] CI YAML reviewed.

## Merge and tag

```sh
git switch main
git merge --no-ff 1.0.2-dev -m "Release 1.0.2"
git tag -a v1.0.2 -m "v1.0.2: CI and roadmap maintenance"
git push origin main
git push origin v1.0.2
```
