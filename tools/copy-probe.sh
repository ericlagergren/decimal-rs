#!/usr/bin/env bash
# Run the same benchmark source on both sides of the numkit rename.
set -euo pipefail
dir=$(bash "$(dirname "$0")/numkit-dir.sh" "$1")
dest="$dir/examples/$3.rs"
cp "$2" "$dest"
if ! grep -qx 'name = "numkit"' "$dir/Cargo.toml"; then
    echo 'use decimal as numkit;' >> "$dest"
fi
