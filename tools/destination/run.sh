#!/usr/bin/env bash
# Run from the repository root. MPD points to a libmpdec installation.
set -euo pipefail
: "${MPD:?Set MPD to a libmpdec prefix with include and lib directories}"
dir=tools/destination
out=${OUT:-target/destination}
mkdir -p "$out"
if [[ -z "${TARGET:-}" ]]; then
    cargo build --release --locked --lib --features alloc
    TARGET="${CARGO_TARGET_DIR:-target}/release"
fi
lib="$TARGET/libnumkit.rlib"
# TARGET can point to the release directory of a pre-rename baseline.
if [[ ! -f "$lib" && -f "$TARGET/libdecimal.rlib" ]]; then
    lib="$TARGET/libdecimal.rlib"
fi
flags=()
while IFS= read -r dep; do
    flags+=("-Ldependency=$dep")
done < <(find "$TARGET" -type f \( -name 'lib*.rlib' -o -name 'libruint_macro-*.so' -o -name 'libruint_macro-*.dylib' \) -exec dirname {} \; | sort -u)
if [[ ${BASELINE:-0} == 1 ]]; then
    flags+=(--cfg baseline)
elif [[ ${PLAIN:-0} == 1 ]]; then
    flags+=(--cfg plain)
fi
for mode in time count; do
    cflags=()
    if [[ $mode == count ]]; then
        flags+=(--cfg count)
        cflags+=(-DCOUNT)
    fi
    "${CC:-cc}" -O3 -Wall -Wextra -I"$MPD/include" "${cflags[@]}" -c "$dir/mpdecimal.c" -o "$out/mpdecimal.o"
    rustc --edition 2024 -O -Dwarnings --extern "numkit=$lib" "${flags[@]}" \
        "$dir/main.rs" -C "link-arg=$out/mpdecimal.o" -C "link-arg=$MPD/lib/libmpdec.a" \
        -C link-arg=-lm -o "$out/$mode"
done
"$out/count" > "$out/counts.csv"
for ((i=1; i<=${RUNS:-5}; i++)); do
    "$out/time" > "$out/time-$i.csv"
done
