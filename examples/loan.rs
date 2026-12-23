//! Post monthly interest to cents and cap the last payment at the amount due.
use decimal::{ConversionError, Rounding, Scaled128};

fn main() -> Result<(), ConversionError> {
    let mut balance: Scaled128 = "1000.00".parse()?;
    let monthly_rate = "0.005".parse()?;
    let installment: Scaled128 = "175.00".parse()?;
    let mut paid = Scaled128::default();

    println!("Month  Interest  Payment  Balance");
    for month in 1..=6 {
        // The contract rounds interest each month, before applying the payment.
        let interest = balance
            .checked_mul_exact(monthly_rate)?
            .rescale(2, Rounding::HalfEven)?;
        let due = balance.checked_add(interest)?;
        let payment = installment.min(due);
        balance = due.checked_sub(payment)?;
        paid = paid.checked_add(payment)?;
        println!("{month:>5}  {interest:>8}  {payment:>7}  {balance:>7}");
    }
    assert_eq!(balance, Scaled128::default());
    assert_eq!(paid, "1017.17".parse()?);
    Ok(())
}
