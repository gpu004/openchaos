set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
base=${BENCH_BASE:-${COMMIT_RANGE%%..*}}
head=$(git rev-parse HEAD)

build() {
  git checkout --quiet --force --detach "$2"
  binary=$(cargo bench --locked -p openchaos-bench --bench sim --no-run 2>&1 | tee "$work/build" |
    sed -n 's/.*(\(.*sim-[0-9a-f]*\)).*/\1/p')
  [ -x "$binary" ] || {
    tail -40 "$work/build"
    exit 1
  }
  cp "$binary" "$work/$1"
}

count() {
  taskset -c "$3" valgrind --tool=callgrind --callgrind-out-file="$OUT/$1.$2.callgrind" \
    "$work/$1" --test "$2" >"$work/$1.$2.log" 2>&1 || {
    tail -20 "$work/$1.$2.log"
    return 1
  }
}

names=$(grep -A1 'divan::bench' crates/openchaos-bench/benches/sim.rs | sed -n 's/.*fn \([a-z_]*\).*/\1/p')
[ -n "$names" ] || {
  echo "bench: found no benchmarks in benches/sim.rs"
  exit 1
}
build base "$base"
build head "$head"

read -r -a cores <<<"$(python3 -c 'import os; print(*sorted(os.sched_getaffinity(0)))')"
turn=0
waiting=()
for name in $names; do
  for side in base head; do
    count "$side" "$name" "${cores[turn % ${#cores[@]}]}" &
    waiting+=($!)
    turn=$((turn + 1))
    if [ $((turn % ${#cores[@]})) = 0 ]; then
      for pid in "${waiting[@]}"; do wait "$pid"; done
      waiting=()
    fi
  done
done
for pid in ${waiting[@]+"${waiting[@]}"}; do wait "$pid"; done

total() { sed -n 's/^\(totals\|summary\): *\([0-9]*\).*/\2/p' "$OUT/$1.$2.callgrind" | tail -1; }
echo "instructions on one core, base $base, head $head"
for name in $names; do
  before=$(total base "$name")
  after=$(total head "$name")
  awk -v n="$name" -v a="$before" -v b="$after" \
    'BEGIN { printf "%-24s %16d %16d %+8.2f%%\n", n, a, b, (b - a) / a * 100 }'
done | tee "$OUT/summary.txt"
