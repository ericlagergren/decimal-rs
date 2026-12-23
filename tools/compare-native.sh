#!/usr/bin/env bash
set -euo pipefail
root=$(pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
baseline=$1
shift
function build_native_crate {
    local revision=$1 dir=$2 crate=$3
    local extra=()
    if [[ "$revision" == *:tables ]]; then
        revision=${revision%:tables}
        extra=(--cfg 'feature="large-dpd-tables"')
    fi
    mkdir "$dir"
    git archive "$revision" | tar -xf - -C "$dir"
    (cd "$dir" && cargo build --quiet --release --locked -p decimal --lib)
    local flags=()
    while IFS= read -r d;do
        flags+=("-Ldependency=$d")
    done < <(find "$dir/target/release" -type f \( -name "libruint-*.rlib" -o -name "libruint_macro-*.so" -o -name "libruint_macro-*.dylib" \) -exec dirname {} \; | sort -u)
    local ruint
    ruint=$(find "$dir/target/release" -name "libruint-*.rlib" -print -quit)
    rustc ${extra[@]+"${extra[@]}"} --crate-type rlib --crate-name "$crate" --edition 2024 -Dwarnings -O "${flags[@]}" --extern ruint="$ruint" "$dir/src/lib.rs" -o "$dir/lib$crate.rlib"
    search+=("${flags[@]}")
}
search=()
build_native_crate "$baseline" "$scratch/base" base
for revision in "$@";do
    (
    dir="$scratch/$revision"
    echo "VERSIONS,$baseline,$revision"
    build_native_crate "$revision" "$dir" trial
    rustc --edition 2024 -Dwarnings -O "${search[@]}" --extern base="$scratch/base/libbase.rlib" --extern trial="$dir/libtrial.rlib" "$root/tools/native.rs" -o "$dir/bench"
    "$dir/bench"
    )
done
