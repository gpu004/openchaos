#!/bin/sh
set -eu

cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
sh scripts/lint-arch.sh
typos
taplo fmt --check
shellcheck scripts/*.sh .githooks/*
actionlint
GH_TOKEN="${GH_TOKEN:-$(gh auth token 2>/dev/null || true)}"
if [ -n "$GH_TOKEN" ]; then
  export GH_TOKEN
  zizmor --pedantic .github/workflows
else
  echo "check: no GitHub token, so zizmor skips its online audits such as ref-version-mismatch" >&2
  zizmor --pedantic --offline .github/workflows
fi
