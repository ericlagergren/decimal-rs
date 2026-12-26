#!/usr/bin/env bash
# Usage from the workspace root: tools/fuzz.sh [seed [case-count]]
set -euo pipefail
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
if [[ -n "${DECNUMBER_ARCHIVE:-}" ]]; then
  cp "$DECNUMBER_ARCHIVE" "$dir/ref.zip"
else
  curl -fsSL --retry 3 https://speleotrove.com/decimal/decNumber-icu-368.zip -o "$dir/ref.zip"
fi
(
  cd "$dir"
  echo '14ec2cf30b58758493a7661b78b80abfb281652b61a425b85cda83173518fe25  ref.zip' | sha256sum -c -
  unzip -q ref.zip
)
src=$dir/decNumber
# Apply the project lint policy to the drivers separately from decNumber.
gcc -std=c11 -O2 -Wall -Wextra -Werror -DDECNUMDIGITS=256 -I"$src" -c tools/decnumber.c -o "$dir/ref.o"
gcc -std=c11 -O2 -DDECNUMDIGITS=256 "$dir/ref.o" "$src"/{decNumber,decContext}.c -lm -o "$dir/ref"
seed=${1:-7219}
count=${2:-24000}
echo "decNumber 3.68 profile=${PROFILE:-bounded} seed=$seed cases=$count"
python3 tools/fuzz.py "$seed" "$count" | "$dir/ref" > "$dir/generated.decTest"
test "$(grep -c ' -> ' "$dir/generated.decTest")" = "$count"
if VERBOSE=1 DEC_TEST_DIR="$dir" cargo test --release --locked --features alloc --test dectest -- --ignored --nocapture --exact dectest >"$dir/log" 2>&1; then
  cat "$dir/log"
else
  head -n 12 "$dir/log"
  grep -q "^Ran $count in 1 files" "$dir/log"
  python3 tools/triage.py "$dir/generated.decTest" "$dir/log"
fi

gcc -std=gnu11 -O2 -Wall -Wextra -Werror -I"$src" -c tools/dpd.c -o "$dir/dpd.o"
gcc -std=gnu11 -O2 "$dir/dpd.o" \
  "$src"/{decimal32,decimal64,decimal128,decNumber,decContext}.c -o "$dir/dpd"
"$dir/dpd" > "$dir/words"
DPD="$dir/words" cargo test --locked --release --test dpd -- --ignored --nocapture
