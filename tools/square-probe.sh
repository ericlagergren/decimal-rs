#!/usr/bin/env bash
# Apply only in a disposable checkout. Both versions get the same public shim.
set -eu
dir=$1
cp "$(dirname "$0")/square-native.rs" "$dir/examples/square_native.rs"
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
