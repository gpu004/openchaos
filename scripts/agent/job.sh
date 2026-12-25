#!/bin/bash
set -u
root=$1 id=$2 commit=$3 limit=$4
export COMMIT_RANGE=$5
job=$root/jobs/$id
export OUT=$job/out
record_exit() {
  echo "$1" >"$job/exit.part"
  mv "$job/exit.part" "$job/exit"
}
trap 'record_exit $?' EXIT
trap 'exit 143' TERM

lanes=4
cores=$(($(nproc) / lanes))
[ "$cores" -le 8 ] || cores=8
[ "$cores" -ge 1 ] || cores=1

lane=
while [ -z "$lane" ]; do
  for ((n = 0; n < lanes; n++)); do
    exec 9>"$root/lanes/$n.lock"
    if flock -n 9; then
      lane=$n
      break
    fi
  done
  [ -n "$lane" ] || sleep 2
done

first=$((lane * cores % $(nproc)))
src=$root/lanes/$lane
echo "lane $lane, cores $first-$((first + cores - 1)), commit $commit"
date +%s >"$job/started"
[ -d "$src/.git" ] || git clone --quiet --no-checkout "$root/repo.git" "$src" || exit 1
cd "$src" || exit 1
git fetch --quiet origin "refs/jobs/$id" || exit 1
git checkout --quiet --force --detach "$commit" || exit 1
git clean -ffdq

export CARGO_BUILD_JOBS=$cores CARGO_TERM_COLOR=never
# shellcheck disable=SC1091
[ ! -f "$root/../env.sh" ] || . "$root/../env.sh"
export CARGO_BUILD_JOBS=$cores
timeout --kill-after=10 "$limit" taskset -c "$first-$((first + cores - 1))" bash "$job/command" 9>&-
