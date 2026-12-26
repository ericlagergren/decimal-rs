#!/usr/bin/env bash
# From the repository root, run with BASE CANDIDATE [--tables]. Use two
# compatible default-feature revisions with the same dependency versions.
# --tables adds the large-dpd-tables feature only to the candidate.
set -euo pipefail
if [[ $# -lt 2 || $# -gt 3 || ( $# -eq 3 && $3 != --tables ) ]]; then
    echo "Usage: bash tools/compare-native.sh BASE CANDIDATE [--tables]" >&2
    exit 2
fi
baseline=$(git rev-parse --verify --end-of-options "$1^{commit}")
candidate=$(git rev-parse --verify --end-of-options "$2^{commit}")
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
search=()

# Give the crates different names so one process can alternate calls.
# Cargo builds the locked dependency graph in a private directory.
build_native_crate() {
    local revision=$1 crate=$2 dir="$scratch/$2"
    local ruint dep array package
    local flags=()
    mkdir "$dir"
    git archive "$revision" | tar -xf - -C "$dir"
    if [[ ${3:-} == --tables ]]; then
        (cd "$dir" && cargo build --quiet --release --locked --lib --features large-dpd-tables)
        flags+=(--cfg 'feature="large-dpd-tables"')
    else
        (cd "$dir" && cargo build --quiet --release --locked --lib)
    fi
    while IFS= read -r dep; do
        flags+=("-Ldependency=$dep")
        search+=("-Ldependency=$dep")
    done < <(find "$dir/target/release" -type f \( -name 'lib*.rlib' -o -name 'libruint_macro-*.so' -o -name 'libruint_macro-*.dylib' \) -exec dirname {} \; | sort -u)
    ruint=$(find "$dir/target/release" -name 'libruint-*.rlib' -print -quit)
    # Numeric uses hybrid-array in revisions with precision-sized storage.
    array=$(find "$dir/target/release" -name 'libhybrid_array-*.rlib' -print -quit)
    if [[ -n $array ]]; then
        flags+=(--extern "hybrid_array=$array")
    fi
    package=$(bash tools/numkit-dir.sh "$dir")
    rustc --crate-type rlib --crate-name "$crate" --edition 2024 -Dwarnings -O \
        "${flags[@]}" --extern ruint="$ruint" "$package/src/lib.rs" -o "$dir/lib$crate.rlib"
    search+=(--extern "$crate=$dir/lib$crate.rlib")
}

unset CARGO_TARGET_DIR CARGO_BUILD_BUILD_DIR
echo "VERSIONS,$baseline,$candidate,${3:-default}"
build_native_crate "$baseline" base
build_native_crate "$candidate" trial "${3:-}"
rustc --edition 2024 -Dwarnings -O "${search[@]}" --test tools/native.rs -o "$scratch/tests"
"$scratch/tests"
rustc --edition 2024 -Dwarnings -O "${search[@]}" tools/native.rs -o "$scratch/bench"
"$scratch/bench" | tee "$scratch/pairs.csv"
{
    echo "Baseline $baseline, candidate $candidate (${3:-default})"
    echo
    echo '| Type | Case | Operation | Base ns/op | Candidate ns/op | Paired speedup |'
    echo '|---|---|---|---:|---:|---:|'
    python3 - "$scratch/pairs.csv" <<'PY'
import collections, csv, statistics, sys
rows = collections.defaultdict(list)
with open(sys.argv[1]) as pairs:
    for tag, bits, case, kind, op, trial, count, a, b in csv.reader(pairs):
        assert tag == 'PAIR' and int(trial) == len(rows[kind, case, op])
        rows[kind, case, op].append((int(a) / int(count), int(b) / int(count)))
assert sum(op in ("mul", "decode") for _, _, op in rows) == 39
assert sum(op == "div" for _, _, op in rows) == 44
assert sum(op == "fma" for _, _, op in rows) == 12
for (kind, case, op), values in rows.items():
    assert len(values) == 24
    left, right = map(statistics.median, zip(*values))
    ratio = statistics.median(a/b for a,b in values)
    print(f'| {kind} | {case} | {op} | {left:.2f} | {right:.2f} | {ratio:.2f}× |')
PY
} >> "${GITHUB_STEP_SUMMARY:-/dev/stdout}"
