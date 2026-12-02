//! Level 3 of the Creusot composition test: toy loan-facility code that uses
//! only the contracts exported by `compose-amount` (level 2). It does not depend
//! on `money-creusot` and cannot see `Amount`'s field or the body of
//! `Amount::value`. See `verification/REPORT.md`, "Addendum: Creusot follow-up".

#![no_std]

use compose_amount::{Amount, Btc, Overflow, PositiveAmount, Rounding, Usd, WidenInto};
// Used only in specifications. Logic functions are removed entirely on stable
// (and `Precision` has only logic methods), so these imports need a cfg.
#[cfg(creusot)]
use compose_amount::{Precision, ceil_div, pow10_spec};
use creusot_std::prelude::*;

/// Basis points times days in a year: `rate_bps * days / DAY_BPS_PER_YEAR` is
/// the fraction of the principal due.
pub const DAY_BPS_PER_YEAR: u64 = 3_650_000;

/// D1: principal plus interest.
#[ensures(match result {
    Some(t) => t.value() == principal.value() + interest.value(),
    None => principal.value() + interest.value() > u128::MAX@,
})]
pub fn total_due(principal: Amount<Usd>, interest: Amount<Usd>) -> Option<Amount<Usd>> {
    principal.checked_add(interest)
}

/// D2: simple interest for `days` days at `rate_bps` basis points a year,
/// rounded up, over math integers.
#[logic(open)]
pub fn interest_spec(principal: Int, rate_bps: Int, days: Int) -> Int {
    ceil_div(principal * rate_bps * days, 3_650_000)
}

/// D2: `interest_spec` on amounts. `None` exactly when the interest does not
/// fit in a `u128`.
#[ensures(match result {
    Some(i) => i.value() == interest_spec(principal.value(), rate_bps@, days@),
    None => interest_spec(principal.value(), rate_bps@, days@) > u128::MAX@,
})]
pub fn interest_for_period(
    principal: Amount<Usd>,
    rate_bps: u32,
    days: u32,
) -> Option<Amount<Usd>> {
    // u32 * u32 < 2^64.
    let num = rate_bps as u64 * days as u64;
    principal.mul_ratio(num, DAY_BPS_PER_YEAR, Rounding::Up)
}

/// D3: accruing one day at a time over-charges by less than one unit per day:
/// `0 <= days * interest(p, r, 1) - interest(p, r, days) < days`.
#[logic]
#[requires(days >= 1 && p >= 0 && r >= 0)]
#[ensures(0 <= days * interest_spec(p, r, 1) - interest_spec(p, r, days))]
#[ensures(days * interest_spec(p, r, 1) - interest_spec(p, r, days) < days)]
pub fn lemma_daily_accrual(p: Int, r: Int, days: Int) {
    pearlite! {
        let d = 3_650_000;
        let x = p * r;
        let q = x / d;
        let m = x % d;
        proof_assert!(x == q * d + m && 0 <= m && m < d);
        proof_assert!(p * r * 1 == x && p * r * days == days * x);
        proof_assert!(days * x == (days * q) * d + days * m);
        proof_assert!(0 <= days * m && days * m < days * d);
        if m == 0 {
            proof_assert!(ceil_div(x, d) == q);
            proof_assert!((days * x) % d == 0 && (days * x) / d == days * q);
        } else {
            proof_assert!(ceil_div(x, d) == q + 1);
            proof_assert!((days * x) / d == days * q + (days * m) / d);
            proof_assert!((days * x) % d == (days * m) % d);
            proof_assert!(0 <= (days * m) / d && (days * m) / d < days);
        }
    }
}

/// D4: the math sum of the values in `s`.
#[logic(open)]
#[variant(s.len())]
pub fn sum_values(s: Seq<Amount<Usd>>) -> Int {
    pearlite! {
        if s.len() == 0 {
            0
        } else {
            sum_values(s.subsequence(0, s.len() - 1)) + s[s.len() - 1].value()
        }
    }
}

/// D4: `sum_values` of a prefix is at most `sum_values` of the whole.
#[logic]
#[variant(s.len() - i)]
#[requires(0 <= i && i <= s.len())]
#[ensures(sum_values(s.subsequence(0, i)) <= sum_values(s))]
pub fn lemma_sum_monotone(s: Seq<Amount<Usd>>, i: Int) {
    pearlite! {
        if i < s.len() {
            proof_assert!(s.subsequence(0, i + 1).subsequence(0, i) == s.subsequence(0, i));
            lemma_sum_monotone(s, i + 1)
        } else {
            proof_assert!(s.subsequence(0, i) == s);
        }
    }
}

/// D4: the sum of `xs`, written with a `for` loop and `?`.
#[ensures(match result {
    Some(t) => t.value() == sum_values(xs@),
    None => sum_values(xs@) > u128::MAX@,
})]
pub fn sum_amounts(xs: &[Amount<Usd>]) -> Option<Amount<Usd>> {
    // Not `Amount::ZERO`: an associated const carries no contract, so from
    // another crate Creusot knows neither its value nor its type invariant.
    let mut total = Amount::from_units(0);
    #[invariant(produced.len() <= xs@.len())]
    #[invariant(total.value() == sum_values(xs@.subsequence(0, produced.len())))]
    for x in xs {
        // `produced` already includes `x` here.
        proof_assert!(*x == xs@[produced.len() - 1]);
        proof_assert!(
            xs@.subsequence(0, produced.len()).subsequence(0, produced.len() - 1)
                == xs@.subsequence(0, produced.len() - 1)
        );
        proof_assert!({ lemma_sum_monotone(xs@, produced.len()); true });
        total = total.checked_add(*x)?;
    }
    proof_assert!(xs@.subsequence(0, xs@.len()) == xs@);
    Some(total)
}

/// D5: sats to milli-sats through the generic `widen_into`.
#[ensures(match result {
    Ok(m) => m.value() == a.value() * 1000,
    Err(_) => a.value() * 1000 > u128::MAX@,
})]
pub fn sats_to_msats(a: Amount<Btc>) -> Result<Amount<Btc, 3>, Overflow> {
    a.widen_into()
}

/// G4: a generic caller, which can only use the contract on the trait method.
#[ensures(match result {
    Ok(m) => m.value() == a.value_of() * pow10_spec(3 - A::sub_of()),
    Err(_) => a.value_of() * pow10_spec(3 - A::sub_of()) > u128::MAX@,
})]
pub fn to_millisats<A: WidenInto<Amount<Btc, 3>>>(a: A) -> Result<Amount<Btc, 3>, Overflow> {
    a.widen_into()
}

/// C7: relies on the type invariant `value() > 0` without checking it: the
/// `None` arm is proved unreachable.
#[ensures(result.value() == p.value() - 1)]
pub fn one_less(p: PositiveAmount<Usd>) -> Amount<Usd> {
    match p.amount().checked_sub(Amount::from_units(1)) {
        Some(a) => a,
        None => {
            proof_assert!(false);
            Amount::from_units(0)
        }
    }
}

/// D6: plain code with no contracts, calling verified functions.
pub fn amount_owed(principal: Amount<Usd>, rate_bps: u32, days: u32) -> Option<Amount<Usd>> {
    let interest = interest_for_period(principal, rate_bps, days)?;
    total_due(principal, interest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_owed_rounds_interest_up() {
        let principal = Amount::<Usd>::from_units(1_000_000);
        // 1_000_000 * 500 * 30 / 3_650_000 = 4109.58..., rounded up.
        assert_eq!(
            amount_owed(principal, 500, 30),
            Some(Amount::from_units(1_004_110))
        );
        assert_eq!(amount_owed(principal, 0, 30), Some(principal));
        // Principal above u64::MAX works now that mul_ratio uses the 128-bit mul_div.
        let big = Amount::<Usd>::from_units(u64::MAX as u128 + 1);
        assert_eq!(
            amount_owed(big, 3_650_000, 1),
            Some(Amount::from_units(2 * (u64::MAX as u128 + 1)))
        );
        // Principal plus interest overflows.
        let max = Amount::<Usd>::from_units(u128::MAX);
        assert_eq!(amount_owed(max, 1, 1), None);
    }

    #[test]
    fn sums_and_conversions() {
        let xs = [
            Amount::<Usd>::from_units(1),
            Amount::from_units(2),
            Amount::from_units(3),
        ];
        assert_eq!(sum_amounts(&xs), Some(Amount::from_units(6)));
        assert_eq!(sum_amounts(&[]), Some(Amount::ZERO));
        let max = [Amount::<Usd>::from_units(u128::MAX), Amount::from_units(1)];
        assert_eq!(sum_amounts(&max), None);
        assert_eq!(
            sats_to_msats(Amount::from_units(2)),
            Ok(Amount::from_units(2000))
        );
        assert_eq!(sats_to_msats(Amount::from_units(u128::MAX)), Err(Overflow));
    }
}
