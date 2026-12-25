//! Operations with the same source for every width and encoding.

/// Numeric API shared by both coefficient widths and encodings.
macro_rules! numeric {
    ($name:ident,$storage:ident,$fields:ident,$p:literal,$ctx:ident) => {
        impl $name {
            /// Compares representations using the decimal total order.
            pub const fn total_cmp(&self, b: &Self) -> Ordering {
                if let Some(z) = kernel::total_order::<layout!($storage), _>(self.tagged(), b.tagged()) {
                    return z;
                }
                self.rare_total_order(*b)
            }

            /// Order representations ignoring their signs.
            pub const fn total_cmp_abs(&self, b: &Self) -> Ordering {
                self.abs().total_cmp(&b.abs())
            }

            /// Fused multiply-add, rounded once to nearest with ties to even.
            pub fn mul_add(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
            ) -> Self {
                self.mul_add_round(b, d, Rounding::HalfEven).0
            }

            /// Constructs from raw native bits, preserving noncanonical encodings.
            pub const fn from_bits(bits: $storage) -> Self {
                Self(bits)
            }

            /// Raw native interchange bits.
            pub const fn to_bits(self) -> $storage {
                self.0
            }

            /// Returns the raw native word in big-endian order.
            pub const fn to_be_bytes(self) -> [u8; size_of::<$storage>()] {
                self.0.to_be_bytes()
            }

            /// Returns the raw native word in little-endian order.
            pub const fn to_le_bytes(self) -> [u8; size_of::<$storage>()] {
                self.0.to_le_bytes()
            }

            /// Reads a big-endian native word without canonicalization.
            pub const fn from_be_bytes(bytes: [u8; size_of::<$storage>()]) -> Self {
                Self(<$storage>::from_be_bytes(bytes))
            }

            /// Reads a little-endian native word without canonicalization.
            pub const fn from_le_bytes(bytes: [u8; size_of::<$storage>()]) -> Self {
                Self(<$storage>::from_le_bytes(bytes))
            }

            /// Read BID bits and canonicalize redundant encodings.
            pub const fn from_bid_bits(bits: $storage) -> Self {
                Self::encode(Self::unpack_word(bits, false))
            }

            /// Canonical binary integer decimal encoding.
            pub const fn to_bid_bits(self) -> $storage {
                Self::pack_word(self.fields(), false)
            }

            /// Read DPD bits and canonicalize redundant encodings.
            pub const fn from_dpd_bits(bits: $storage) -> Self {
                if <Self as Sealed>::DPD {
                    Self::from_bits(bits).canonical()
                } else {
                    Self::encode(Self::unpack_word(bits, true))
                }
            }

            /// Canonical densely packed decimal encoding.
            pub const fn to_dpd_bits(self) -> $storage {
                if <Self as Sealed>::DPD {
                    self.canonical().to_bits()
                } else {
                    Self::pack_word(self.fields(), true)
                }
            }

            /// Pack fields that already fit this format.
            #[inline]
            pub(crate) const fn encode(x: $fields) -> Self {
                Self(Self::pack_word(x, <Self as Sealed>::DPD))
            }

            /// Pack fields in either encoding.
            #[inline(always)]
            const fn pack_word(x: $fields, dpd: bool) -> $storage {
                layout!(join $storage, layout!(pack $storage, x, dpd))
            }

            /// Unpack the native word directly into the shared carrier.
            #[inline]
            pub(crate) const fn fields(self) -> $fields {
                layout!(unpack $storage, self.tagged())
            }

            /// Decode native bits of either encoding.
            #[inline]
            const fn unpack_word(bits: $storage, dpd: bool) -> $fields {
                layout!(unpack $storage, Self::limbs(bits, dpd))
            }

            /// Decode a same-width operand of either encoding.
            fn operand<B: DecimalEncoding<Bits = $storage>>(b: B) -> $fields {
                Self::unpack_word(b.to_bits(), B::DPD)
            }

            #[cfg(feature = "alloc")]
            /// Packs one rounded result and propagates its arithmetic conditions.
            fn pack(x: &Decimal, flags: Status) -> (Self, Status) {
                // A correctly rounded result has at most Self::DIGITS digits. Fail closed
                // if a future kernel accidentally supplies a wide intermediate.
                match $fields::from_rounded(x) {
                    Some(fields) => (Self::encode(fields), flags),
                    None => (Self::NAN, flags | Status::INVALID_OPERATION),
                }
            }

            #[cfg(feature = "alloc")]
            /// Converts a decimal and returns the conditions raised.
            ///
            /// A signaling NaN remains signaling. If the payload is
            /// too long, the least significant digits are retained.
            /// Arithmetic on a signaling NaN subsequently raises
            /// [`Status::INVALID_OPERATION`].
            pub fn round_from(x: &Decimal, mode: Rounding) -> (Self, Status) {
                let mut c = Context::$ctx.with_rounding(mode);
                let mut z = c.round(x);
                if x.is_signaling() {
                    z.kind = Kind::Signaling;
                    c.clear_status();
                }
                Self::pack(&z, c.status())
            }

            /// Round any decimal operand directly to this format and report
            /// IEEE conditions. Conversion preserves signaling NaNs and keeps
            /// the least significant digits of oversized diagnostic payloads.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::Range`] when an external operand
            /// supplies no usable representation. IEEE overflow is a status.
            pub fn try_from_with_status(
                x: &impl DecimalOperand,
                mode: Rounding,
            ) -> Result<(Self, Status), ConversionError> {
                if let Some(mut v) = x.bounded() {
                    if v.kind != Kind::Finite {
                        if let Some(limit) = 10u128.checked_pow($p - 1) {
                            v.coeff %= limit;
                        }
                        return Ok((Self::encode(v.into()), Status::EMPTY));
                    }
                    return Ok(Self::reduction_round(v.wide(), mode));
                }
                if let Some(v) = x.wide_word() {
                    if v.kind == Kind::Finite {
                        return Ok(Self::reduction_round(v.wide(), mode));
                    }
                    if v.kind == Kind::Infinite {
                        return Ok((Self::INFINITY.with_sign(v.neg), Status::EMPTY));
                    }
                    let payload = v.wide().m % crate::bounded::ten($p - 1);
                    return Ok((
                        Self::encode($fields {
                            kind: v.kind,
                            neg: v.neg,
                            exp: 0,
                            coeff: payload.wrapping_to(),
                        }),
                        Status::EMPTY,
                    ));
                }
                if let Some(v) = crate::traits::number::extended(x) {
                    return Ok(Self::reduction_round(v, mode));
                }
                #[cfg(feature = "alloc")]
                {
                    Ok(Self::round_from(x.as_decimal().as_ref(), mode))
                }
                #[cfg(not(feature = "alloc"))]
                {
                    Err(ConversionError::Range)
                }
            }

            /// Native bits and whether they are DPD.
            #[inline(always)]
            const fn tag_bits(self) -> ($storage, bool) {
                (self.to_bits(), <Self as Sealed>::DPD)
            }
            /// Sums that the shared kernel leaves to the general one. Keep
            /// this code and its stack frame out of the common path.
            #[cold]
            #[inline(never)]
            const fn rare_sum(
                self,
                b: ($storage, bool),
                sub: bool,
                mode: Rounding,
            ) -> (Self, Status) {
                let b = Self::unpack_word(b.0, b.1);
                Self::result(Self::FORMAT.const_sum(self.fields(), b, sub, mode))
            }
            /// Products that the shared kernel leaves to the general one.
            #[cold]
            #[inline(never)]
            const fn rare_product(self, b: ($storage, bool), mode: Rounding) -> (Self, Status) {
                let b = Self::unpack_word(b.0, b.1);
                Self::result(Self::FORMAT.const_product(self.fields(), b, None, mode))
            }
            /// Fused results that the shared kernel leaves to the general one.
            #[cold]
            #[inline(never)]
            const fn rare_fused(
                self,
                b: ($storage, bool),
                c: ($storage, bool),
                mode: Rounding,
            ) -> (Self, Status) {
                let (b, c) = (Self::unpack_word(b.0, b.1), Self::unpack_word(c.0, c.1));
                Self::result(Self::FORMAT.const_product(self.fields(), b, Some(c), mode))
            }
            /// Sums of two products that the shared kernel leaves to the
            /// general one.
            #[cold]
            #[inline(never)]
            const fn rare_products(
                self,
                [b, c, d]: [($storage, bool); 3],
                sub: bool,
                mode: Rounding,
            ) -> (Self, Status) {
                Self::result(Self::FORMAT.products(
                    [
                        self.fields(),
                        Self::unpack_word(b.0, b.1),
                        Self::unpack_word(c.0, c.1),
                        Self::unpack_word(d.0, d.1),
                    ],
                    sub,
                    mode,
                ))
            }
            /// Quotients that the shared kernel leaves to the general one.
            #[cold]
            #[inline(never)]
            const fn rare_quotient(self, b: ($storage, bool), mode: Rounding) -> (Self, Status) {
                let b = Self::unpack_word(b.0, b.1);
                Self::result(Self::FORMAT.const_divide(self.fields(), b, mode))
            }
            /// Square roots of infinities, NaNs and negative numbers.
            #[cold]
            #[inline(never)]
            const fn rare_sqrt(self, mode: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.sqrt(self.fields(), mode))
            }
            /// Remainders that the shared kernel leaves to the general one,
            /// invalid results included.
            #[cold]
            #[inline(never)]
            fn rare_remainder(self, b: ($storage, bool), mode: Rounding) -> (Self, Status) {
                let b = Self::unpack_word(b.0, b.1);
                Self::result(Self::FORMAT.remainder(self.fields(), b, mode))
            }
            /// Total order with an infinity or a NaN.
            #[cold]
            #[inline(never)]
            const fn rare_total_order(self, b: Self) -> Ordering {
                self.fields().total_cmp(b.fields())
            }
            /// Scaled numbers that the shared kernel leaves to the general one.
            #[cold]
            #[inline(never)]
            const fn rare_scaleb(self, power: i32, mode: Rounding) -> (Self, Status) {
                let x = self.fields();
                if !matches!(x.kind, Kind::Finite) {
                    return self.round_to_int(mode);
                }
                let mut v = x.wide();
                v.e += power as i64;
                Self::result(Self::rare_rounding(&v, mode))
            }
            /// Quantized numbers that the shared kernel leaves to the general
            /// one, invalid results included.
            #[cold]
            #[inline(never)]
            const fn rare_quantize(self, scale: i64, mode: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.quantize(self.fields(), scale, mode))
            }
            /// Comparisons of products with an infinity or a NaN.
            #[cold]
            #[inline(never)]
            const fn rare_compare_products(
                self,
                [b, c, d]: [($storage, bool); 3],
            ) -> Option<Ordering> {
                Self::FORMAT.compare_products([
                    self.fields(),
                    Self::unpack_word(b.0, b.1),
                    Self::unpack_word(c.0, c.1),
                    Self::unpack_word(d.0, d.1),
                ])
            }
            /// Comparisons with an infinity or a NaN.
            #[cold]
            #[inline(never)]
            fn rare_compare(self, b: Self) -> Option<Ordering> {
                self.fields().compare(b.fields())
            }
            /// This word as an operand of the shared kernel.
            #[inline(always)]
            const fn tagged(self) -> codec::Tagged<{ layout!(count $storage) }> {
                Self::limbs(self.to_bits(), <Self as Sealed>::DPD)
            }
            /// An operand in either encoding of the same width.
            #[inline(always)]
            fn tag<B: DecimalEncoding<Bits = $storage>>(
                b: B,
            ) -> codec::Tagged<{ layout!(count $storage) }> {
                Self::limbs(b.to_bits(), B::DPD)
            }
            /// Bits of an operand in either encoding of the same width.
            #[inline(always)]
            fn raw<B: DecimalEncoding<Bits = $storage>>(b: B) -> ($storage, bool) {
                (b.to_bits(), B::DPD)
            }
            /// Native bits with their encoding, for the shared kernel.
            #[inline(always)]
            const fn limbs(x: $storage, dpd: bool) -> codec::Tagged<{ layout!(count $storage) }> {
                (layout!(split $storage, x), dpd)
            }
            /// Wrap a result of the shared kernel.
            #[inline(always)]
            const fn native(
                (z, flags): ([u64; layout!(count $storage)], Status),
            ) -> (Self, Status) {
                (Self::from_bits(layout!(join $storage, z)), flags)
            }

            /// Same-encoding `add_round` with ties to even in constant expressions.
            pub const fn const_add(self, b: Self) -> Self {
                self.const_add_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `add_round` with explicit rounding and flags.
            pub const fn const_add_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::sum::<layout!($storage), _>(self.tagged(), b.tagged(), false, mode) {
                    return Self::native(z);
                }
                self.rare_sum(b.tag_bits(), false, mode)
            }

            /// Same-encoding `sub_round` with ties to even in constant expressions.
            pub const fn const_sub(self, b: Self) -> Self {
                self.const_sub_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `sub_round` with explicit rounding and flags.
            pub const fn const_sub_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::sum::<layout!($storage), _>(self.tagged(), b.tagged(), true, mode) {
                    return Self::native(z);
                }
                self.rare_sum(b.tag_bits(), true, mode)
            }

            /// Same-encoding `mul_round` with ties to even in constant expressions.
            pub const fn const_mul(self, b: Self) -> Self {
                self.const_mul_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `mul_round` with explicit rounding and flags.
            pub const fn const_mul_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::product::<layout!($storage), _>(self.tagged(), b.tagged(), mode) {
                    return Self::native(z);
                }
                self.rare_product(b.tag_bits(), mode)
            }

            /// Same-encoding `mul_add_round` with ties to even in constant expressions.
            pub const fn const_mul_add(self, b: Self, c: Self) -> Self {
                self.const_mul_add_round(b, c, Rounding::HalfEven).0
            }
            /// Same-encoding `mul_add_round` with explicit rounding and flags.
            pub const fn const_mul_add_round(
                self,
                b: Self,
                c: Self,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::fused::<layout!($storage), _>(self.tagged(), b.tagged(), c.tagged(), mode) {
                    return Self::native(z);
                }
                self.rare_fused(b.tag_bits(), c.tag_bits(), mode)
            }

            /// Same-encoding `div_round` with ties to even in constant expressions.
            pub const fn const_div(self, b: Self) -> Self {
                self.const_div_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `div_round` with explicit rounding and flags.
            pub const fn const_div_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                layout!(same_divide $storage, Self, self, b, mode)
            }

            /// Same-encoding `rem_round` with ties to even in constant expressions.
            pub const fn const_rem(self, b: Self) -> Self {
                self.const_rem_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `rem_round` with explicit rounding and flags.
            pub const fn const_rem_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::remainder::<layout!($storage), _>(self.tagged(), b.tagged()) {
                    return Self::native(z);
                }
                Self::result(Self::FORMAT.const_remainder(self.fields(), b.fields(), $p, mode))
            }

            /// Adds with explicit rounding and flags.
            pub fn add_round<B: DecimalEncoding<Bits = $storage>>(
                self,
                b: B,
                r: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::sum::<layout!($storage), _>(self.tagged(), Self::tag(b), false, r) {
                    return Self::native(z);
                }
                self.rare_sum((b.to_bits(), B::DPD), false, r)
            }

            /// Subtracts with explicit rounding and flags.
            pub fn sub_round<B: DecimalEncoding<Bits = $storage>>(
                self,
                b: B,
                r: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::sum::<layout!($storage), _>(self.tagged(), Self::tag(b), true, r) {
                    return Self::native(z);
                }
                self.rare_sum((b.to_bits(), B::DPD), true, r)
            }

            /// Multiplies with explicit rounding and flags.
            pub fn mul_round<B: DecimalEncoding<Bits = $storage>>(
                self,
                b: B,
                r: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::product::<layout!($storage), _>(self.tagged(), Self::tag(b), r) {
                    return Self::native(z);
                }
                self.rare_product((b.to_bits(), B::DPD), r)
            }

            /// Divides with explicit rounding and flags.
            pub fn div_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                r: Rounding,
            ) -> (Self, Status) {
                layout!(divide $storage, Self, self, b, r)
            }

            /// Encode fields which have already been rounded once.
            #[inline]
            const fn result((x, flags): ($fields, Status)) -> (Self, Status) {
                (Self::encode(x), flags)
            }

            /// Round a bounded intermediate.
            #[inline]
            const fn round_value(v: &crate::bounded::Value, mode: Rounding) -> ($fields, Status) {
                match finish::value::<layout!($storage), _>(v, mode) {
                    Some((x, flags)) => ($fields::rounded(x), flags),
                    None => Self::rare_rounding(v, mode),
                }
            }

            /// Round an exact number of up to 128 bits.
            #[inline]
            const fn round_short(
                neg: bool,
                m: u128,
                e: i64,
                mode: Rounding,
            ) -> ($fields, Status) {
                match finish::compact::<layout!($storage), _>(neg, m, e, mode) {
                    Some((x, flags)) => ($fields::rounded(x), flags),
                    None => {
                        let m = crate::traits::integer::extend(m);
                        Self::rare_rounding(&crate::bounded::Value::new(neg, m, e), mode)
                    }
                }
            }

            /// Results next to the exponent limits. The rounding itself is
            /// out of line.
            #[cold]
            #[inline]
            const fn rare_rounding(v: &crate::bounded::Value, mode: Rounding) -> ($fields, Status) {
                let (x, flags) = finish::round_value::<layout!($storage), _>(v, mode);
                ($fields::rounded(x), flags)
            }

            /// Narrow a bounded intermediate directly to the target word.
            pub(crate) const fn reduction_round(
                v: crate::bounded::Value,
                mode: Rounding,
            ) -> (Self, Status) {
                Self::result(Self::round_value(&v, mode))
            }

            /// Round a bounded result to nearest with ties to even.
            pub(crate) const fn rounded(v: crate::bounded::Value) -> Self {
                Self::reduction_round(v, Rounding::HalfEven).0
            }

            /// Convert a bounded operand with IEEE status in a constant expression.
            /// Preserve signaling state and keep low diagnostic digits.
            pub const fn const_from_with_status(
                x: crate::ConstOperand,
                mode: Rounding,
            ) -> (Self, Status) {
                if matches!(x.0.kind, Kind::Finite) {
                    return Self::reduction_round(x.0.wide(), mode);
                }
                let payload = x.diagnostic($p - 1);
                (Self::encode($fields::diagnostic(payload)), Status::EMPTY)
            }

            /// Check that a cross-format conversion is numerically exact.
            pub(crate) const fn exact(x: Decoded) -> Result<Self, ConversionError> {
                if matches!(x.kind, Kind::Finite) {
                    return Self::exact_finite(x.wide());
                }
                Self::exact_wide(Fields {
                    kind: x.kind,
                    ..Fields::finite(x.neg, x.coeff, 0)
                })
            }

            /// Preserve the full diagnostic across an exact conversion.
            pub(crate) const fn exact_wide(x: Fields) -> Result<Self, ConversionError> {
                if matches!(x.kind, Kind::Finite) {
                    return Self::exact_finite(x.wide());
                }
                if !crate::bounded::greater(crate::bounded::POWERS[$p - 1], x.wide().m) {
                    return Err(ConversionError::Inexact);
                }
                Ok(Self::encode($fields::diagnostic(x)))
            }

            /// Preserve the preferred quantum until the format requires a shift.
            pub(crate) const fn exact_finite(
                v: crate::bounded::Value,
            ) -> Result<Self, ConversionError> {
                Self::exact_result(Self::reduction_round(v, Rounding::HalfEven), false)
            }

            /// An exact subnormal is valid. Discarding only zeros affects
            /// the quantum, but leaves the numerical value unchanged.
            const fn exact_result(
                (value, flags): (Self, Status),
                quantum: bool,
            ) -> Result<Self, ConversionError> {
                if flags.contains(Status::OVERFLOW) {
                    Err(ConversionError::Range)
                } else if flags.contains(Status::INEXACT)
                    || quantum
                        && (flags.contains(Status::ROUNDED) || flags.contains(Status::CLAMPED))
                {
                    Err(ConversionError::Inexact)
                } else {
                    Ok(value)
                }
            }

            /// Parse with one rounding step and report all conditions.
            /// Special values retain their sign, signaling bit and payload.
            ///
            /// # Errors
            ///
            /// Rejects invalid syntax and oversized NaN payloads. An exponent of
            /// any length is valid and can overflow or underflow.
            pub fn parse_round(s: &str, mode: Rounding) -> Result<(Self, Status), ParseError> {
                Self::read(s, false, mode)
            }

            /// [`Self::parse_round`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects invalid syntax and oversized NaN payloads.
            pub const fn const_parse_round(
                s: &str,
                mode: Rounding,
            ) -> Result<(Self, Status), ParseError> {
                Self::const_read(s, false, mode)
            }

            /// Round text once. The exact parsers are strict and reject
            /// exponents outside every format.
            fn read(s: &str, strict: bool, mode: Rounding) -> Result<(Self, Status), ParseError> {
                match literal::short_runtime(s) {
                    Some(z) => Ok(Self::scanned(z, mode)),
                    None => Self::read_general(s, strict, mode),
                }
            }

            /// [`Self::read`] in a constant expression.
            const fn const_read(
                s: &str,
                strict: bool,
                mode: Rounding,
            ) -> Result<(Self, Status), ParseError> {
                match literal::short(s) {
                    Some(z) => Ok(Self::scanned(z, mode)),
                    None => Self::read_general(s, strict, mode),
                }
            }

            /// Round a short number.
            #[inline]
            const fn scanned((neg, m, e): (bool, u128, i64), mode: Rounding) -> (Self, Status) {
                Self::result(Self::round_short(neg, m, e, mode))
            }

            /// Round text that the short scanners decline.
            const fn read_general(
                s: &str,
                strict: bool,
                mode: Rounding,
            ) -> Result<(Self, Status), ParseError> {
                let Ok((kind, v)) = literal::general(s, strict) else {
                    return Err(ParseError);
                };
                if matches!(kind, Kind::Finite) {
                    return Ok(Self::result(Self::round_value(&v, mode)));
                }
                if !crate::bounded::greater(crate::bounded::POWERS[$p - 1], v.m) {
                    return Err(ParseError);
                }
                let [a, b, c, d, ..] = v.m.into_limbs();
                let x = Fields {
                    kind,
                    neg: v.neg,
                    exp: 0,
                    coeff: Bits256::from_limbs([a, b, c, d]),
                };
                Ok((Self::encode($fields::diagnostic(x)), Status::EMPTY))
            }

            /// Parse without changing the value. The exponent may change
            /// to fit the format. Use [`Self::parse_quantum`] to forbid this.
            ///
            /// # Errors
            ///
            /// Rejects invalid input, overflow and any numerical rounding.
            pub fn parse_exact(s: &str) -> Result<Self, ConversionError> {
                Self::strict_result(Self::read(s, true, Rounding::HalfEven), false)
            }

            /// [`Self::parse_exact`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects invalid input, overflow and any numerical rounding.
            pub const fn const_parse_exact(s: &str) -> Result<Self, ConversionError> {
                Self::strict_result(Self::const_read(s, true, Rounding::HalfEven), false)
            }

            /// Parse without changing either the value or its exponent.
            /// This preserves signed zero and significant trailing zeros.
            ///
            /// # Errors
            ///
            /// Also rejects exact clamping and discarded trailing zeros.
            pub fn parse_quantum(s: &str) -> Result<Self, ConversionError> {
                Self::strict_result(Self::read(s, true, Rounding::HalfEven), true)
            }

            /// [`Self::parse_quantum`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Also rejects exact clamping and discarded trailing zeros.
            pub const fn const_parse_quantum(s: &str) -> Result<Self, ConversionError> {
                Self::strict_result(Self::const_read(s, true, Rounding::HalfEven), true)
            }

            /// Reject text and any change that the strict parsers forbid.
            const fn strict_result(
                result: Result<(Self, Status), ParseError>,
                quantum: bool,
            ) -> Result<Self, ConversionError> {
                match result {
                    Ok(pair) => Self::exact_result(pair, quantum),
                    Err(ParseError) => Err(ConversionError::Invalid),
                }
            }

            /// Fused multiply-add with explicit rounding and flags.
            pub fn mul_add_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
                r: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::fused::<layout!($storage), _>(self.tagged(), Self::tag(b), Self::tag(d), r) {
                    return Self::native(z);
                }
                self.rare_fused(Self::raw(b), Self::raw(d), r)
            }

            /// Same-encoding comparison of two unrounded products in a constant expression.
            pub const fn const_cmp_products(self, b: Self, c: Self, d: Self) -> Option<Ordering> {
                let z = kernel::compare_products::<layout!($storage), _>([self.tagged(), b.tagged(), c.tagged(), d.tagged()]);
                if z.is_some() {
                    return z;
                }
                self.rare_compare_products([b.tag_bits(), c.tag_bits(), d.tag_bits()])
            }

            /// Compute `self * b + c * d` in a constant expression, ties to even.
            pub const fn const_mul_add_mul(self, b: Self, c: Self, d: Self) -> Self {
                self.const_mul_add_mul_round(b, c, d, Rounding::HalfEven).0
            }

            /// Same-encoding `mul_add_mul_round` for constant expressions.
            pub const fn const_mul_add_mul_round(
                self,
                b: Self,
                c: Self,
                d: Self,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::products::<layout!($storage), _>([self.tagged(), b.tagged(), c.tagged(), d.tagged()], false, mode) {
                    return Self::native(z);
                }
                self.rare_products([b.tag_bits(), c.tag_bits(), d.tag_bits()], false, mode)
            }

            /// Compute `self * b - c * d` in a constant expression, ties to even.
            pub const fn const_mul_sub_mul(self, b: Self, c: Self, d: Self) -> Self {
                self.const_mul_sub_mul_round(b, c, d, Rounding::HalfEven).0
            }

            /// Same-encoding `mul_sub_mul_round` for constant expressions.
            pub const fn const_mul_sub_mul_round(
                self,
                b: Self,
                c: Self,
                d: Self,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::products::<layout!($storage), _>([self.tagged(), b.tagged(), c.tagged(), d.tagged()], true, mode) {
                    return Self::native(z);
                }
                self.rare_products([b.tag_bits(), c.tag_bits(), d.tag_bits()], true, mode)
            }

            /// Compare two exact products. NaNs and zero times infinity are unordered.
            pub fn cmp_products(
                &self,
                b: &impl DecimalEncoding<Bits = $storage>,
                c: &impl DecimalEncoding<Bits = $storage>,
                d: &impl DecimalEncoding<Bits = $storage>,
            ) -> Option<Ordering> {
                let z = kernel::compare_products::<layout!($storage), _>([self.tagged(), Self::tag(*b), Self::tag(*c), Self::tag(*d)]);
                if z.is_some() {
                    return z;
                }
                self.rare_compare_products([Self::raw(*b), Self::raw(*c), Self::raw(*d)])
            }

            /// Compute `self * b + c * d`, rounding once to nearest, ties to even.
            pub fn mul_add_mul(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                c: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
            ) -> Self {
                self.mul_add_mul_round(b, c, d, Rounding::HalfEven).0
            }

            /// Compute `self * b + c * d`, returning only the final rounding conditions.
            pub fn mul_add_mul_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                c: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::products::<layout!($storage), _>([self.tagged(), Self::tag(b), Self::tag(c), Self::tag(d)], false, mode) {
                    return Self::native(z);
                }
                self.rare_products([Self::raw(b), Self::raw(c), Self::raw(d)], false, mode)
            }

            /// Compute `self * b - c * d`, rounding once to nearest, ties to even.
            pub fn mul_sub_mul(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                c: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
            ) -> Self {
                self.mul_sub_mul_round(b, c, d, Rounding::HalfEven).0
            }

            /// Compute `self * b - c * d`, returning only the final rounding conditions.
            pub fn mul_sub_mul_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                c: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::products::<layout!($storage), _>([self.tagged(), Self::tag(b), Self::tag(c), Self::tag(d)], true, mode) {
                    return Self::native(z);
                }
                self.rare_products([Self::raw(b), Self::raw(c), Self::raw(d)], true, mode)
            }

            /// Square root rounded to nearest, ties to even.
            #[inline]
            pub const fn sqrt(self) -> Self {
                self.sqrt_round(Rounding::HalfEven).0
            }

            /// Square root with the same signature as [`crate::DecimalRoots::try_sqrt`].
            ///
            /// # Errors
            ///
            /// Invalid operands produce an IEEE NaN inside `Ok`.
            #[inline]
            pub const fn try_sqrt(&self) -> Result<Self, crate::ConversionError> {
                Ok(self.sqrt())
            }

            /// Square root in the requested rounding direction, with conditions.
            #[inline]
            pub const fn sqrt_round(self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::sqrt::<layout!($storage), _>(self.tagged(), mode) {
                    return Self::native(z);
                }
                self.rare_sqrt(mode)
            }

            /// Truncating remainder, including invalid quotient diagnostics.
            pub fn rem_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::remainder::<layout!($storage), _>(self.tagged(), Self::tag(b)) {
                    return Self::native(z);
                }
                self.rare_remainder(Self::raw(b), mode)
            }

            /// Multiply by a power of ten and round once to the word format.
            pub const fn scaleb_round(self, power: i32, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::scaled::<layout!($storage), _>(self.tagged(), power as i64) {
                    return Self::native(z);
                }
                self.rare_scaleb(power, mode)
            }

            /// Round to the requested number of fractional places.
            pub const fn quantize_round(self, scale: i64, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::quantize::<layout!($storage), _>(self.tagged(), scale, mode) {
                    return Self::native(z);
                }
                self.rare_quantize(scale, mode)
            }

            /// Round to an integer, preserving positive exponents and infinities.
            pub const fn round_to_int(self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::integral::<layout!($storage), _>(self.tagged(), mode) {
                    return Self::native(z);
                }
                let x = self.fields();
                if matches!(x.kind, Kind::Infinite) {
                    return (Self::encode(x), Status::EMPTY);
                }
                self.rare_quantize(0, mode)
            }

            /// Round a fast approximation without conditions.
            #[inline(never)]
            pub(crate) const fn quick_round(
                op: crate::elementary::approx::Op,
                mode: Rounding,
            ) -> Option<Self> {
                match Self::MATH.attempt(op, mode) {
                    Some(z) => Some(Self::math_result(z).0),
                    None => None,
                }
            }

            /// Same-encoding path for the concrete angle methods.
            pub(crate) const fn polar_round(self, x: Self, mode: Rounding) -> (Self, Status) {
                Self::math_result(Self::MATH.polar(
                    self.fields().math_word(),
                    x.fields().math_word(),
                    mode,
                ))
            }

            /// Polar angle of (x, self) in radians, preserving signed axes.
            /// An undecidable rounding signals [`Status::INSUFFICIENT_STORAGE`].
            pub fn atan2_round(
                self,
                x: impl DecimalEncoding<Bits = $storage>,
                mode: Rounding,
            ) -> (Self, Status) {
                Self::math_result(Self::MATH.polar(
                    self.fields().into(),
                    Self::operand(x).into(),
                    mode,
                ))
            }

            /// Adjacent number toward positive infinity.
            pub const fn next_up(self) -> Self {
                let z = neighbor::next::<layout!($storage), _>(self.tagged(), false);
                Self::from_bits(layout!(join $storage, z))
            }

            /// Adjacent number toward negative infinity.
            pub const fn next_down(self) -> Self {
                let z = neighbor::next::<layout!($storage), _>(self.tagged(), true);
                Self::from_bits(layout!(join $storage, z))
            }

            /// Adjacent number toward the target.
            pub const fn next_toward(self, target: Self) -> Self {
                let z = neighbor::toward::<layout!($storage), _>(self.tagged(), target.tagged());
                Self::from_bits(layout!(join $storage, z))
            }
        }

        #[cfg(feature = "alloc")]
        impl TryFrom<&Decimal> for $name {
            type Error = crate::ConversionError;

            fn try_from(x: &Decimal) -> Result<Self, Self::Error> {
                let (z, flags) = Self::round_from(x, Rounding::HalfEven);
                if flags.contains(Status::OVERFLOW) {
                    return Err(crate::ConversionError::Range);
                }
                if flags.contains(Status::INEXACT) || x.is_nan() && x.precision() >= Self::DIGITS {
                    return Err(crate::ConversionError::Inexact);
                }
                Ok(z)
            }
        }

        #[cfg(feature = "alloc")]
        impl From<$name> for Decimal {
            fn from(x: $name) -> Self {
                x.to_decimal()
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::ZERO
            }
        }

        impl FromStr for $name {
            type Err = ParseError;

            fn from_str(s: &str) -> Result<Self, ParseError> {
                Self::parse_round(s, Rounding::HalfEven).map(|(value, _)| value)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.fields().display(f, None)
            }
        }

        impl PartialEq for $name {
            fn eq(&self, b: &Self) -> bool {
                self.partial_cmp(b) == Some(Ordering::Equal)
            }
        }

        impl PartialOrd for $name {
            fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
                kernel::compare::<layout!($storage), _>(self.tagged(), b.tagged())
                    .or_else(|| self.rare_compare(*b))
            }
        }

        impl ops::Neg for &$name {
            type Output = $name;

            fn neg(self) -> $name {
                -*self
            }
        }

        impl ops::Neg for $name {
            type Output = Self;

            fn neg(self) -> Self {
                self.with_sign(!self.is_sign_negative())
            }
        }
    };
}
