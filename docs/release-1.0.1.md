# 1.0.1 release checklist

Release focus: documentation corrections after 1.0.0.

## Scope

- [x] README current release and backend policy updated.
- [x] Stale preview wording removed from current docs.

## Verification

- [x] `cargo fmt --all --check`
- [x] `cargo clippy --all-targets -- -D warnings`
- [x] `cargo test --all`

## Merge and tag

```sh
git switch main
git merge --no-ff 1.0.1-dev -m "Release 1.0.1"
git tag -a v1.0.1 -m "v1.0.1: documentation corrections"
git push origin main
git push origin v1.0.1
```
