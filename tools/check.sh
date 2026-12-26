#!/usr/bin/env bash
# Requires Python 3, mpmath, GNU MPFR 4.2 (libmpfr6), GCC (BID) and Rust.
set -euo pipefail
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cargo test --locked --all-features
cargo test --locked
if [[ -z "${DEC_TEST_ARCHIVE:-}" ]]; then
  curl --fail --location --retry 3 https://speleotrove.com/decimal/dectest.zip -o "$dir/dectest.zip"
else
  cp "$DEC_TEST_ARCHIVE" "$dir/dectest.zip"
fi
(
  cd "$dir"
  echo 'b70a224cd52e82b7a8150aedac5efa2d0cb3941696fd829bdbe674f9f65c3926  dectest.zip' | sha256sum -c -
  unzip -q dectest.zip -d cases
)
DEC_TEST_DIR="$dir/cases" PINNED_DEC_TEST=1 cargo test --locked --features alloc --release --test dectest -- --ignored --nocapture

if [[ -z "${DEC_SUBSET_ARCHIVE:-}" ]]; then
  curl --fail --location --retry 3 https://speleotrove.com/decimal/dectest0.zip -o "$dir/dectest0.zip"
else
  cp "$DEC_SUBSET_ARCHIVE" "$dir/dectest0.zip"
fi
(
  cd "$dir"
  echo 'f74c6657ba2b934110ff4729c4394e5bd4c8848e7c82716f0f9016484a23a655  dectest0.zip' | sha256sum -c -
  unzip -q dectest0.zip -d subset
)
python3 tools/check_ln.py
python3 tools/check_atan2.py
DEC_TEST_DIR="$dir/subset" PINNED_SUBSET=1 cargo test --locked --features alloc --release --test dectest -- --ignored --nocapture --exact dectest

# Every operation against libmpdec, first in varied contexts and then in the
# five interchange widths, which also run on the native kernels.
mkdir "$dir/varied" "$dir/words"
python3 tools/libmpdec.py 1739 200000 > "$dir/varied/generated.decTest"
python3 tools/libmpdec.py 7219 200000 words > "$dir/words/generated.decTest"
for vectors in varied words; do
  DEC_TEST_DIR="$dir/$vectors" cargo test --locked --features alloc --release --test dectest -- --ignored --nocapture
done

python3 tools/oracle.py > "$dir/arithmetic"
python3 tools/oracle.py trig > "$dir/trig"
python3 tools/oracle.py fixed-trig > "$dir/fixed-trig"
python3 tools/extended.py > "$dir/extended"
python3 tools/transcendental.py > "$dir/mpfr"
MPFR_VECTORS="$dir/mpfr" cargo test --locked --release --test transcendental -- --ignored --nocapture
python3 tools/fixed.py > "$dir/fixed"
gcc -std=gnu11 -O2 -Wall -Wextra -Werror tools/bid.c -o "$dir/gcc-bid"
"$dir/gcc-bid" > "$dir/bid"
EXTENDED="$dir/extended" ORACLE="$dir/arithmetic" FIXED_TRIG="$dir/fixed-trig" TRIG="$dir/trig" FIXED="$dir/fixed" BID="$dir/bid" \
  cargo test --locked --features alloc --release --test differential -- --ignored --nocapture --test-threads=1

# Optional comparison against a local checkout of the reference Go module.
if [[ -n "${GO_DECIMAL_DIR:-}" || -n "${GO_ORACLE:-}" ]]; then
  if [[ -n "${GO_ORACLE:-}" ]]; then
    cp "$GO_ORACLE" "$dir/go"
  else
    root=$PWD
    (cd "$GO_DECIMAL_DIR" && go run "$root/tools/oracle.go") > "$dir/go"
  fi
  python3 tools/oracle.py "$dir/go" > "$dir/reference"
  ORACLE="$dir/reference" cargo test --locked --features alloc --release --test differential arithmetic -- --ignored --nocapture
  # Compare Go's literal, scale and flags against the independent result.
  # Numeric or flag discrepancies are fatal. Report scale differences explicitly.
  python3 - "$dir/go" "$dir/reference" <<'PY'
from decimal import Decimal
from sys import argv
count = differences = 0
with open(argv[1]) as go, open(argv[2]) as ref:
    for left, right in zip(go, ref, strict=True):
        a, b = left.split(), right.split()
        if a[:6] != b[:6] or a[7:] != b[7:] or Decimal(a[6]) != Decimal(b[6]):
            raise ValueError((a, b))
        if a[6] != b[6]:
            print(f"Go {a[0]} {a[3]} {a[4]} returned {a[6]}, reference {b[6]}")
            differences += 1
        count += 1
print(f"Compared {count} Go results, {differences} representation differences")
PY
fi
