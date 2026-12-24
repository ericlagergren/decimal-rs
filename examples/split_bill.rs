//! Split a charge or refund so the shares always add back to the original amount.
use core::num::NonZeroUsize;

use decimal::{ConversionError, Fixed64};

type Cents = Fixed64<2>;

fn main() -> Result<(), ConversionError> {
    let people = NonZeroUsize::new(3).ok_or(ConversionError::DivisionByZero)?;
    let bill: Cents = "10.00".parse()?;
    let refund = bill.checked_neg()?;

    let mut paid = Cents::default();
    for (charge, credit) in bill
        .allocate_evenly(people)
        .zip(refund.allocate_evenly(people))
    {
        println!("Charge {charge}, refund {credit}");
        assert_eq!(credit, charge.checked_neg()?);
        paid = paid.checked_add(charge)?;
    }
    assert_eq!(paid, bill);
    assert!(
        bill.allocate_evenly(people)
            .map(Cents::raw)
            .eq([334, 333, 333])
    );
    Ok(())
}
