#!/bin/sh
set -eu

half="${1:-all}"

if [ -z "${OPENCHAOS_LOCAL:-}" ] && [ -n "$(git config --get openchaos.remote || true)" ]; then
  exec python3 "$(dirname "$0")/dev" run "sh scripts/check.sh $half"
fi

export RUSTFLAGS="${RUSTFLAGS:---cfg tokio_unstable -D warnings}"
export RUSTDOCFLAGS="${RUSTDOCFLAGS:---cfg tokio_unstable -D warnings}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

step() {
  name="$1"
  shift
  touch "$work/$name.unfinished"
  started="$(date +%s)"
  if "$@" >"$work/$name.log" 2>&1; then
    echo "ok      $name ($(($(date +%s) - started)) s)"
    rm "$work/$name.unfinished"
  else
    printf '%s\n%s\n' "FAILED  $name: $*" "$(tail -n 50 "$work/$name.log")"
    echo "$*" >"$work/$name.unfinished"
    return 1
  fi
}

rust() {
  step format cargo fmt --all -- --check || true
  step clippy cargo clippy --quiet --locked --workspace --all-targets --all-features --keep-going -- -D warnings || {
    echo "tests and docs did not run: fix clippy first" >"$work/rust.skipped"
    return
  }
  step build cargo test --quiet --locked --workspace --all-targets --no-run || return 0
  step tests-units cargo test --quiet --locked --workspace --lib --bins --examples --benches --no-fail-fast &
  for test in $(for path in crates/*/tests/*; do basename "$path" .rs; done | sort -u); do
    step "tests-$test" cargo test --quiet --locked --workspace --test "$test" --no-fail-fast &
  done
  wait
  step doctests cargo test --quiet --locked --workspace --doc || true
  step docs cargo doc --quiet --locked --workspace --no-deps || true
  if command -v valgrind >/dev/null 2>&1; then
    step example cargo build --quiet --locked -p openchaos-bench --example plans || true
    step determinism cargo test --quiet --locked -p openchaos-bench --test determinism -- --ignored || true
  else
    echo "no valgrind, so no callgrind determinism test" >"$work/rust.skipped"
  fi
}

commit_subjects() {
  commits="$(git rev-list "${COMMIT_RANGE:-origin/main..HEAD}")" || return 1
  rejected=0
  for commit in $commits; do
    git log -1 --format=%B "$commit" >"$work/message"
    sh .githooks/commit-msg "$work/message" || {
      echo "  in commit $commit" >&2
      rejected=1
    }
  done
  return "$rejected"
}

repo() {
  step architecture sh scripts/lint-arch.sh &
  step gate-diff python3 scripts/gate_diff.py &
  step gate-selftest sh scripts/gate-selftest.sh &
  step dev-selftest python3 scripts/dev_selftest.py &
  step commit-subjects commit_subjects &
  step spelling uvx typos@1.53.0 &
  step toml uvx taplo@0.9.3 fmt --check &
  step shell uvx --from shellcheck-py==0.12.0.1 shellcheck scripts/*.sh scripts/agent/job.sh .githooks/* &
  step bench-shell uvx --from shellcheck-py==0.12.0.1 shellcheck --shell=bash scripts/agent/bench.sh &
  step workflows uvx --from actionlint-py==1.7.12.25 --with shellcheck-py==0.12.0.1 actionlint &
  GH_TOKEN="${GH_TOKEN:-$(gh auth token 2>/dev/null || true)}"
  if [ -n "$GH_TOKEN" ]; then
    export GH_TOKEN
    step workflow-security uvx zizmor@1.33.1 --pedantic .github/workflows &
  else
    step workflow-security uvx zizmor@1.33.1 --pedantic --offline .github/workflows &
    echo "zizmor ran offline, so only CI sees moved action tags" >"$work/repo.skipped"
  fi
  wait
}

if [ "$half" != rust ] && ! command -v uvx >/dev/null 2>&1; then
  echo "check.sh: uv is missing. Install it: https://docs.astral.sh/uv/getting-started/installation/" >&2
  exit 1
fi

case "$half" in
  rust) rust ;;
  repo) repo ;;
  all)
    repo &
    rust
    wait
    ;;
  *)
    echo "usage: check.sh [rust|repo]" >&2
    exit 2
    ;;
esac

skipped="$(cat "$work"/*.skipped 2>/dev/null | sed 's/.*/ (&)/' | tr -d '\n')"
for left in "$work"/*.unfinished; do
  [ -e "$left" ] || continue
  echo "  $(basename "$left" .unfinished): $(cat "$left")" >>"$work/failed"
done
if [ -e "$work/failed" ]; then
  echo "check.sh $half: FAILED$skipped"
  cat "$work/failed"
  exit 1
fi
echo "check.sh $half: passed$skipped"
