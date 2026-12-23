//! Split a charge or refund so the shares always add back to the original amount.
use core::num::NonZeroU32;

use decimal::{ConversionError, Fixed64};

type Cents = Fixed64<2>;

fn split(total: Cents, people: NonZeroU32) -> impl Iterator<Item = Cents> {
    // Divide whole cents. Give the first few people one extra cent each,
    // in the same order for a refund as for the original charge.
    let count = i64::from(people.get());
    let base = total.raw() / count;
    let remainder = total.raw() % count;
    (0..count).map(move |i| {
        let extra = if i < remainder.abs() {
            remainder.signum()
        } else {
            0
        };
        Cents::from_raw(base + extra)
    })
}

fn main() -> Result<(), ConversionError> {
    let people = NonZeroU32::new(3).ok_or(ConversionError::DivisionByZero)?;
    let bill: Cents = "10.00".parse()?;
    let refund = bill.checked_neg()?;

    let mut paid = Cents::default();
    for (charge, credit) in split(bill, people).zip(split(refund, people)) {
        println!("Charge {charge}, refund {credit}");
        assert_eq!(credit, charge.checked_neg()?);
        paid = paid.checked_add(charge)?;
    }
    assert_eq!(paid, bill);
    assert!(split(bill, people).map(Cents::raw).eq([334, 333, 333]));
    Ok(())
}
