"""Measure stripped consumers. Pass a baseline checkout to report without assertions."""
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import tomllib

root = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
if (root / "crates/numkit/Cargo.toml").is_file():
    root = root / "crates/numkit"
package = tomllib.loads((root / "Cargo.toml").read_text())["package"]["name"]
table = (root / "src/math/turns.bin").read_bytes()
cases = {
    "add": ("Bid256::ONE", "x+x", False),
    "small": ("Bid64::ONE", "x.try_sin()", False),
    "pair": ("Dpd128::ONE", "x.sin_cos_round(r)", False),
    "fixed": ("Fixed64::<2>::from_raw(1)", "x.try_sin()", False),
    "half": ("Bid256::ONE", "x.sin_pi_round(r)", False),
    "inverse": ("Decimal::ONE", "Context::default().asin(&x)", False),
    "wide": ("Bid256::MAX", "x.sin_round(r)", True),
    "scaled": ("Scaled256::from_i128(1,-33000)", "x.try_sin()", True),
    "decimal": ("Decimal::ONE", "Context::default().sin(&x)", True),
}
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    (path / "src/bin").mkdir(parents=True)
    (path / "Cargo.toml").write_text(f"""
[package]
name = "trig-size"
version = "0.0.0"
edition = "2024"
[dependencies]
numkit = {{ package = '{package}', path = '{root}', features = ["alloc"] }}
[profile.release]
strip = true
""")
    for name, (value, expr, _) in cases.items():
        (path / f"src/bin/{name}.rs").write_text(f"""
#![allow(unused)]
use numkit::*;
use std::hint::black_box;
fn main() {{
    let r = Rounding::HalfEven;
    let x = black_box({value});
    let _ = black_box({expr});
}}
""")
    target = path / "target"
    subprocess.run(["cargo", "build", "--release", "--target-dir", target], cwd=path, check=True)
    for name, (_, _, expected) in cases.items():
        data = (target / "release" / (name + (".exe" if os.name == "nt" else ""))).read_bytes()
        copies = data.count(table)
        print(name, len(data), copies, flush=True)
        if len(sys.argv) == 1 and copies != int(expected):
            raise SystemExit(f"{name}: unexpected packed table count {copies}")
