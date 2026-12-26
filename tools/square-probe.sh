#!/usr/bin/env bash
# Apply only in a disposable checkout. Both versions get the same public shim.
set -eu
dir=$(bash "$(dirname "$0")/numkit-dir.sh" "$1")
bash "$(dirname "$0")/copy-probe.sh" "$1" "$(dirname "$0")/square-native.rs" square_native
if [[ ! -f "$dir/src/coeff/radix/square.rs" ]]; then
    cat >> "$dir/src/coeff/radix.rs" <<'RS'
mod square {
    pub(super) const fn workspace(n: usize) -> usize { super::space(n) }
    pub(super) const fn write(z: &mut [u64], a: &[u64], s: &mut [u64]) {
        super::product(z,a,a,s);
    }
}
RS
fi
cat >> "$dir/src/coeff/radix.rs" <<'RS'
#[doc(hidden)]
pub mod square_probe {
    pub fn space_for(n:usize) -> usize {super::square::workspace(n)}
    #[inline(never)]
    pub fn square(z:&mut[u64], a:&[u64],s:&mut[u64]) {super::square::write(z,a,s);}
    #[inline(never)]
    pub fn product(z:&mut[u64], a:&[u64],b:&[u64],s:&mut[u64]) {super::product(z,a,b,s);}
}
RS
echo 'pub use radix::square_probe;' >> "$dir/src/coeff.rs"
echo '#[doc(hidden)] pub use coeff::square_probe;' >> "$dir/src/lib.rs"
# Compare the binary adapter with the old self-product on the same inputs.
binary=multiply
if grep -q 'pub(crate) fn square(' "$dir/src/coeff/wide.rs"; then binary=square; fi
if [[ "$binary" == square ]]; then
    echo '#[doc(hidden)] pub fn binary_square(x:&BigUint)->BigUint {wide::square(x)}' >> "$dir/src/coeff.rs"
else
    echo '#[doc(hidden)] pub fn binary_square(x:&BigUint)->BigUint {wide::multiply(x,x)}' >> "$dir/src/coeff.rs"
fi
echo '#[doc(hidden)] pub use coeff::binary_square;' >> "$dir/src/lib.rs"

# Only the revision with the recursive square kernels supports calibration.
if grep -q '^const fn kar(' "$dir/src/coeff/radix/square.rs"; then
    cat >> "$dir/src/coeff/radix/square.rs" <<'RS'
#[doc(hidden)]
#[inline(never)]
pub fn force(kind:u8,z:&mut[u64],a:&[u64],s:&mut[u64]) {
    match kind {
        0=>triangle(z,a),
        1=>kar(z,a,s),
        2=>toom(z,a,s),
        3=>ntt::apply::<true>(z,a,a,s,transform_len(a.len())),
        _=>unreachable!(),
    }
}
RS
    echo 'pub use square::force;' >> "$dir/src/coeff/radix.rs"
else
    echo '#[doc(hidden)] pub fn force(_:u8,_:&mut[u64],_:&[u64],_:&mut[u64]) {unreachable!()}' >> "$dir/src/coeff/radix.rs"
fi
echo 'pub use radix::force;' >> "$dir/src/coeff.rs"
echo '#[doc(hidden)] pub use coeff::force;' >> "$dir/src/lib.rs"
