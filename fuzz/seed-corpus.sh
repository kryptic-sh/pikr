#!/bin/sh
# Copy the committed seeds into the corpus a cargo-fuzz run writes to.
#
# cargo-fuzz has no seed-corpus concept, and libFuzzer writes the units it
# generates into the first corpus directory it is given, so a run pointed at
# `seeds/` would fill the committed inputs' directory with hash-named units.
# Seed first, then fuzz against `corpus/<target>`:
#
#   sh fuzz/seed-corpus.sh calc_expr
#   cargo +nightly fuzz run calc_expr
#
# With no arguments every target that has seeds is seeded.
set -eu

unset CDPATH
here=$(cd -- "$(dirname -- "$0")" && pwd)

seed_one() {
    target=$1
    src="$here/seeds/$target"
    [ -d "$src" ] || return 0
    dest="$here/corpus/$target"
    mkdir -p "$dest"
    for seed in "$src"/*; do
        [ -e "$seed" ] || continue
        # Unconditional: an edited committed seed has to replace the stale copy.
        # libFuzzer names the units it generates by hash, so it never writes a
        # file under a seed's own name and `-n` would protect nothing.
        cp -f "$seed" "$dest/"
    done
    printf 'seeded %s\n' "$target"
}

if [ "$#" -eq 0 ]; then
    for src in "$here"/seeds/*/; do
        src=${src%/}
        seed_one "${src##*/}"
    done
else
    for target in "$@"; do
        seed_one "$target"
    done
fi
