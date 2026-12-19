#!/bin/sh
# Checks specs/ with AnTT, then computes every row of the test vectors with the verified model. Usage: check-math.sh RATTLE_REPO [ANTT_BINARY_DIR]
set -eu
repo=$(cd "$1" && pwd)
bin=${2:-$repo/antt/target/release}
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM
mkdir "$work/lib" "$work/cache"
cp -R "${SPECS:-$here/specs}" "$work/lib/src"
cat >"$work/lib/antt-project.json" <<JSON
{
  "name": "node_clock_specs",
  "mounts": {
    "Rattle.node_clock.specs": ".",
    "RattleIntegers": "$repo/rattle/logic/semantics/integers",
    "native": "$repo/antt/lib/native",
    "std": "$repo/antt/lib"
  },
  "native-extensions": ["nat"]
}
JSON
{
  echo 'from Rattle.node_clock.specs use reading'
  echo 'from Rattle.node_clock.specs.Lemmas use computed'
  echo 'from RattleIntegers.Integer use negative, pos'
  echo 'from std.Path use refl, ◌≡◌'
  awk -F '\t' '{
    skew = $1 ~ /^-/ ? "(negative " substr($1, 2) ")" : "(pos " $1 ")"
    printf "\nlocal_%d : reading %s (pos %s) %s ≡ %s\nlocal_%d = refl\n", NR, skew, $2, $3, $6, NR
    printf "\nat_%d : computed %s %s %s %s ≡ %s\nat_%d = refl\n", NR, skew, $2, $4, $5, $7, NR
  }' "${VECTORS:-$here/../../crates/openchaos-core/testdata/node_clock_vectors.tsv}"
} >"$work/lib/src/Vectors.antt"
{
  echo 'mod Vectors'
  cat "$work/lib/src/Lib.antt"
} >"$work/Lib.antt"
mv "$work/Lib.antt" "$work/lib/src/Lib.antt"
export ANTT_CACHE_DIR="$work/cache"
"$bin/antt" check -j "${JOBS:-2}" "$work/lib/src"

if ! ls "$work"/cache/*.oantt >/dev/null 2>&1; then
  echo 'check-math: not rechecked with antt-core, since AnTT writes checked files only on Linux' >&2
  exit 0
fi
for theorem in computed_is_earliest reaches_iff_possible earliest_unique reading_monotone; do
  "$bin/antt-core" --allow-native-ext nat --show "Rattle.node_clock.specs.Lemmas.$theorem" "$work/cache"
done
