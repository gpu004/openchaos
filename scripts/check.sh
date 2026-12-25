#!/bin/sh
set -eu

half="${1:-all}"
skipped=""
failed=""

if [ -z "${OPENCHAOS_LOCAL:-}" ] && [ -n "$(git config --get openchaos.remote || true)" ]; then
  exec python3 "$(dirname "$0")/dev" run "sh scripts/check.sh $half"
fi

export RUSTFLAGS="${RUSTFLAGS:---cfg tokio_unstable -D warnings}"
export RUSTDOCFLAGS="${RUSTDOCFLAGS:---cfg tokio_unstable -D warnings}"
output="$(mktemp)"
message="$(mktemp)"
trap 'rm -f "$output" "$message"' EXIT

step() {
  name="$1"
  shift
  started="$(date +%s)"
  if "$@" >"$output" 2>&1; then
    echo "ok      $name ($(($(date +%s) - started)) s)"
  else
    echo "FAILED  $name: $*"
    tail -n 50 "$output"
    failed="$failed
  $name: $*"
    return 1
  fi
}

rust() {
  step format cargo fmt --all -- --check || true
  step clippy cargo clippy --quiet --locked --workspace --all-targets --all-features --keep-going -- -D warnings || {
    skipped=" (tests and docs did not run: fix clippy first)"
    return
  }
  step tests cargo test --quiet --locked --workspace --all-targets --no-fail-fast || true
  step doctests cargo test --quiet --locked --workspace --doc || true
  step docs cargo doc --quiet --locked --workspace --no-deps || true
  if command -v valgrind >/dev/null 2>&1; then
    step example cargo build --quiet --locked -p openchaos-bench --example plans || true
    step determinism cargo test --quiet --locked -p openchaos-bench --test determinism -- --ignored || true
  else
    skipped=" (skipped: no valgrind, so no callgrind determinism test)"
  fi
}

commit_subjects() {
  commits="$(git rev-list "${COMMIT_RANGE:-origin/main..HEAD}")" || return 1
  rejected=0
  for commit in $commits; do
    git log -1 --format=%B "$commit" >"$message"
    sh .githooks/commit-msg "$message" || {
      echo "  in commit $commit" >&2
      rejected=1
    }
  done
  return "$rejected"
}

repo() {
  step architecture sh scripts/lint-arch.sh || true
  step gate-diff python3 scripts/gate_diff.py || true
  step gate-selftest sh scripts/gate-selftest.sh || true
  step dev-selftest python3 scripts/dev_selftest.py || true
  step commit-subjects commit_subjects || true
  step spelling uvx typos@1.53.0 || true
  step toml uvx taplo@0.9.3 fmt --check || true
  step shell uvx --from shellcheck-py==0.11.0.1 shellcheck scripts/*.sh scripts/agent/job.sh .githooks/* || true
  step bench-shell uvx --from shellcheck-py==0.11.0.1 shellcheck --shell=bash scripts/agent/bench.sh || true
  step workflows uvx --from actionlint-py==1.7.12.25 --with shellcheck-py==0.11.0.1 actionlint || true
  GH_TOKEN="${GH_TOKEN:-$(gh auth token 2>/dev/null || true)}"
  if [ -n "$GH_TOKEN" ]; then
    export GH_TOKEN
    step workflow-security uvx zizmor@1.33.1 --pedantic .github/workflows || true
  else
    step workflow-security uvx zizmor@1.33.1 --pedantic --offline .github/workflows || true
    skipped="$skipped (zizmor ran offline, so only CI sees moved action tags)"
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

if [ -n "$failed" ]; then
  echo "check.sh $half: FAILED$skipped$failed"
  exit 1
fi
echo "check.sh $half: passed$skipped"
