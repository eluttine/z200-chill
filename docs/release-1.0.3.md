# 1.0.3 release checklist

Release focus: clean-CI test fix after the LLVM default switch.

## Scope

- [x] Native procedures example selects `--backend=c`.
- [x] CLI suite verified with example target directories removed.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`
- [x] `rm -rf examples/*/target`
- [x] `cargo test --test cli`

## Merge and tag

```sh
git switch main
git merge --no-ff 1.0.3-dev -m "Release 1.0.3"
git tag -a v1.0.3 -m "v1.0.3: clean-CI test fix"
git push origin main
git push origin v1.0.3
```
