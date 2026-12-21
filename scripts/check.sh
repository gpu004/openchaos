#!/bin/sh
set -eu

half="${1:-all}"
skipped=""

rust() {
  cargo fmt --all -- --check
  cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
  cargo test --locked --workspace --all-targets
  cargo test --locked --workspace --doc
  RUSTDOCFLAGS="--cfg tokio_unstable -D warnings" cargo doc --locked --workspace --no-deps
  if command -v valgrind >/dev/null 2>&1; then
    cargo build --locked -p openchaos-bench --example sim_runs
    cargo test --locked -p openchaos-bench --test determinism -- --ignored
  else
    skipped=" (skipped: no valgrind, so no callgrind determinism test)"
  fi
}

commit_subjects() {
  commits="$(git rev-list "${COMMIT_RANGE:-origin/main..HEAD}")"
  message="$(mktemp)"
  rejected=0
  for commit in $commits; do
    git log -1 --format=%B "$commit" >"$message"
    sh .githooks/commit-msg "$message" || {
      echo "  in commit $commit" >&2
      rejected=1
    }
  done
  rm -f "$message"
  return "$rejected"
}

repo() {
  sh scripts/lint-arch.sh
  sh scripts/gate-selftest.sh
  commit_subjects
  uvx typos@1.53.0
  uvx taplo@0.9.3 fmt --check
  uvx --from shellcheck-py==0.11.0.1 shellcheck scripts/*.sh .githooks/*
  uvx --from actionlint-py==1.7.12.25 --with shellcheck-py==0.11.0.1 actionlint
  GH_TOKEN="${GH_TOKEN:-$(gh auth token 2>/dev/null || true)}"
  if [ -n "$GH_TOKEN" ]; then
    export GH_TOKEN
    echo "zizmor: online"
    uvx zizmor@1.33.1 --pedantic .github/workflows
  else
    echo "zizmor: offline, so moved action tags go unseen. Set GH_TOKEN for the online audits."
    uvx zizmor@1.33.1 --pedantic --offline .github/workflows
  fi
}

if [ "$half" != rust ] && ! command -v uvx >/dev/null 2>&1; then
  echo "check.sh: uv is missing. Install it: https://docs.astral.sh/uv/getting-started/installation/" >&2
  exit 1
fi

case "$half" in
  rust) rust ;;
  repo) repo ;;
  all)
    repo
    rust
    ;;
  *)
    echo "usage: check.sh [rust|repo]" >&2
    exit 2
    ;;
esac
echo "check.sh $half: passed$skipped"
