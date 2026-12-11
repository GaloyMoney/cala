//! The std integer types as numbers: one widening path to a sign and a
//! `u128` magnitude, and the proved cores every integer impl delegates to.
//!
//! Conversions (`From`, `TryFrom`, both directions) cover every std integer
//! type. Arithmetic takes exactly one integer type per sign, `u64` on an
//! unsigned number and `i64` on a signed one (`ops.rs`), so an unsuffixed
//! literal infers; another width is converted first (`u64::from(n)`,
//! `Rational::from(n)`).

// As in `rational`: `match` is written out so the proofs can attach to each arm.
#![allow(clippy::manual_map, clippy::question_mark)]

use crate::{
    AnyScale, AtScale, FixedPoint, Overflow, Rational, RescaleRejection, Scale, Sign, Signed,
};

#[cfg(creusot)]
use crate::spec::*;
#[cfg(creusot)]
use creusot_std::macros::*;

mod sealed {
    pub trait Sealed {}
}

/// A std integer type: `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`,
/// `i16`, `i32`, `i64`, `i128`, `isize`. Sealed. Every integer reaches the
/// arithmetic through one widening path, its sign and its magnitude as a
/// `u128`.
pub trait Integer: sealed::Sealed + Copy {
    /// The value, in logic.
    #[cfg(creusot)]
    #[logic]
    fn int_log(self) -> creusot_std::logic::Int;

    /// Whether the value is below zero, and its magnitude.
    #[cfg_attr(creusot, ensures(result.0 == (self.int_log() < 0)
        && result.1@ == if self.int_log() < 0 { -self.int_log() } else { self.int_log() }))]
    fn sign_magnitude(self) -> (bool, u128);

    /// The integer `-magnitude` when `negative`, else `magnitude`, if it fits
    /// this type. `None` when it does not: for a signed type when the
    /// magnitude is above `MAX` (so `MIN` itself is not reached, as for every
    /// conversion out of a number), for an unsigned type when it is above
    /// `MAX` or negative and not zero.
    #[cfg_attr(creusot, ensures(match result {
        Some(r) => r.int_log() == if negative { -magnitude@ } else { magnitude@ },
        None => true,
    }))]
    fn from_sign_magnitude(negative: bool, magnitude: u128) -> Option<Self>;
}

macro_rules! unsigned_integer {
    ($($t:ty),*) => {$(
impl sealed::Sealed for $t {}

impl Integer for $t {
    #[cfg(creusot)]
    #[logic(open)]
    fn int_log(self) -> creusot_std::logic::Int {
        pearlite! { self@ }
    }

    #[cfg_attr(creusot, ensures(result.0 == (self.int_log() < 0)
        && result.1@ == if self.int_log() < 0 { -self.int_log() } else { self.int_log() }))]
    // A widening cast: no unsigned std integer is wider than 128 bits.
    #[allow(clippy::cast_lossless)]
    fn sign_magnitude(self) -> (bool, u128) {
        (false, self as u128)
    }

    #[cfg_attr(creusot, ensures(match result {
        Some(r) => r.int_log() == if negative { -magnitude@ } else { magnitude@ },
        None => true,
    }))]
    // The range is checked on the line before the cast.
    #[allow(clippy::cast_possible_truncation, clippy::cast_lossless)]
    fn from_sign_magnitude(negative: bool, magnitude: u128) -> Option<Self> {
        if negative && magnitude != 0 {
            return None;
        }
        if magnitude > (<$t>::MAX as u128) {
            return None;
        }
        Some(magnitude as $t)
    }
}
    )*};
}

macro_rules! signed_integer {
    ($($t:ty),*) => {$(
impl sealed::Sealed for $t {}

impl Integer for $t {
    #[cfg(creusot)]
    #[logic(open)]
    fn int_log(self) -> creusot_std::logic::Int {
        pearlite! { self@ }
    }

    #[cfg_attr(creusot, ensures(result.0 == (self.int_log() < 0)
        && result.1@ == if self.int_log() < 0 { -self.int_log() } else { self.int_log() }))]
    // A widening cast: no std integer is wider than 128 bits.
    #[allow(clippy::cast_lossless)]
    fn sign_magnitude(self) -> (bool, u128) {
        (self < 0, self.unsigned_abs() as u128)
    }

    #[cfg_attr(creusot, ensures(match result {
        Some(r) => r.int_log() == if negative { -magnitude@ } else { magnitude@ },
        None => true,
    }))]
    // The magnitude is checked to be at most `MAX` before the cast.
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::cast_lossless)]
    fn from_sign_magnitude(negative: bool, magnitude: u128) -> Option<Self> {
        if magnitude > (<$t>::MAX.unsigned_abs() as u128) {
            return None;
        }
        let m = magnitude as $t;
        proof_assert!(m@ == magnitude@ && 0 <= m@);
        if negative {
            // `0 - m` is at least `-MAX`, so it fits.
            match (0 as $t).checked_sub(m) {
                Some(n) => Some(n),
                None => {
                    proof_assert!(false);
                    None
                }
            }
        } else {
            Some(m)
        }
    }
}
    )*};
}

unsigned_integer!(u8, u16, u32, u64, u128, usize);
signed_integer!(i8, i16, i32, i64, i128, isize);

// ------------------------------------------------------------- proved cores
//
// Each per-type impl (here, in `ops.rs` and in `std_traits.rs`) is one call
// of one of these.

/// The whole number `k` as a rational of the sign `S`. An unsigned rational
/// is only made from a value that is not negative.
#[cfg_attr(creusot, requires(!S::signed_log() ==> k.int_log() >= 0))]
#[cfg_attr(creusot, ensures(result.snum_log() == k.int_log() && result.den_log() == 1))]
pub(crate) fn int_rational<S: Sign, I: Integer>(k: I) -> Rational<S> {
    let (negative, magnitude) = k.sign_magnitude();
    proof_assert!({
        lemma_gcd_one(magnitude@);
        true
    });
    let r = Rational::from_parts(negative, magnitude, 1);
    proof_assert!(r.den_log() == 1);
    proof_assert!(r.snum_log() == if negative { -magnitude@ } else { magnitude@ });
    r
}

/// The whole number `k` as a decimal at scale 0, exactly.
#[cfg_attr(creusot, requires(!S::signed_log() ==> k.int_log() >= 0))]
#[cfg_attr(creusot, ensures(result.value38() == k.int_log() * pow10_spec(38)
    && result.scale_log() == 0 && result.exponent_log() == 0))]
pub(crate) fn int_fixed<S: Sign, I: Integer>(k: I) -> FixedPoint<AnyScale, S> {
    let (negative, magnitude) = k.sign_magnitude();
    proof_assert!(pow10_spec(0) == 1);
    let r = FixedPoint::from_stored(magnitude, 0, negative, AnyScale::from_raw(0));
    proof_assert!(r.mag38() == magnitude@ * pow10_spec(38));
    proof_assert!(negative ==> -(magnitude@ * pow10_spec(38)) == k.int_log() * pow10_spec(38));
    r
}

/// The whole number `k` at the static scale `N`, exactly: `Overflow` when its
/// units do not fit, `Inexact` at a negative scale when `k` is not a
/// multiple of `10^-N`.
#[cfg_attr(creusot, requires(!S::signed_log() ==> k.int_log() >= 0))]
#[cfg_attr(creusot, ensures(match result {
    Ok(r) => r.value38() == k.int_log() * pow10_spec(38),
    Err(RescaleRejection::Overflow(_)) => true,
    Err(RescaleRejection::Inexact(_)) => AtScale::<N>.scale_log() < 0,
}))]
pub(crate) fn int_fixed_at<const N: i8, S: Sign, I: Integer>(
    k: I,
) -> Result<FixedPoint<AtScale<N>, S>, RescaleRejection> {
    let () = AtScale::<N>::VALID;
    let whole = int_fixed::<S, I>(k);
    whole.rescale_in(AtScale)
}

/// A signed decimal times any integer at the same scale: the stored units
/// times the magnitude, the sign flipped for a negative integer. `Overflow`
/// exactly when those units do not fit.
#[cfg_attr(creusot, ensures(match result {
    Ok(r) => r.value38() == x.value38() * k.int_log()
        && r.units_log() == x.units_log()
            * (if k.int_log() < 0 { -k.int_log() } else { k.int_log() })
        && r.scale_value_log() == x.scale_value_log(),
    Err(_) => x.units_log() * (if k.int_log() < 0 { -k.int_log() } else { k.int_log() })
        > u128::MAX@,
}))]
pub(crate) fn mul_signed_int<Sc: Scale, I: Integer>(
    x: FixedPoint<Sc, Signed>,
    k: I,
) -> Result<FixedPoint<Sc, Signed>, Overflow> {
    let (negative, magnitude) = k.sign_magnitude();
    match x.mul_int(magnitude) {
        Ok(r) => {
            if negative {
                let n = r.neg();
                proof_assert!(n.value38() == -(x.value38() * magnitude@));
                proof_assert!(x.value38() * k.int_log() == -(x.value38() * magnitude@));
                Ok(n)
            } else {
                Ok(r)
            }
        }
        Err(e) => Err(e),
    }
}

/// A decimal as an integer, exactly: `Inexact` when it has a fractional part,
/// `Overflow` when it does not fit the type (a negative value into an
/// unsigned type included).
#[cfg_attr(creusot, ensures(match result {
    Ok(n) => n.int_log() * pow10_spec(38) == x.value38(),
    Err(_) => true,
}))]
pub(crate) fn whole_fixed<Sc: Scale, S: Sign, I: Integer>(
    x: FixedPoint<Sc, S>,
) -> Result<I, RescaleRejection> {
    let magnitude = match x.whole_magnitude() {
        Ok(magnitude) => magnitude,
        Err(e) => return Err(e),
    };
    let negative = x.stored_negative();
    match I::from_sign_magnitude(negative, magnitude) {
        Some(n) => {
            proof_assert!(magnitude@ * pow10_spec(38) == x.mag38());
            proof_assert!(negative ==>
                n.int_log() * pow10_spec(38) == -(magnitude@ * pow10_spec(38)));
            Ok(n)
        }
        None => Err(RescaleRejection::Overflow(Overflow)),
    }
}

/// A rational as an integer, exactly: `Inexact` exactly when it is not whole,
/// `Overflow` when it does not fit the type (a negative value into an
/// unsigned type included).
#[cfg_attr(creusot, ensures(match result {
    Ok(n) => n.int_log() == r.snum_log() && r.den_log() == 1,
    Err(RescaleRejection::Inexact(_)) => r.den_log() != 1,
    Err(RescaleRejection::Overflow(_)) => r.den_log() == 1,
}))]
pub(crate) fn whole_rational<S: Sign, I: Integer>(r: Rational<S>) -> Result<I, RescaleRejection> {
    if r.den() != 1 {
        return Err(RescaleRejection::Inexact(crate::Inexact));
    }
    match I::from_sign_magnitude(r.is_negative(), r.num()) {
        Some(n) => Ok(n),
        None => Err(RescaleRejection::Overflow(Overflow)),
    }
}

// ------------------------------------------------------------- conversions

macro_rules! from_integer {
    ($sign:ty, $g:tt, $($t:ty),*) => {$(
        from_integer!(@one $sign, $g, $t);
    )*};
    (@one $sign:ty, [$($generics:tt)*], $t:ty) => {
impl<$($generics)*> From<$t> for Rational<$sign> {
    /// The whole number `value`.
    #[cfg_attr(creusot, ensures(result.snum_log() == value@ && result.den_log() == 1))]
    fn from(value: $t) -> Self {
        int_rational(value)
    }
}

impl<$($generics)*> From<$t> for FixedPoint<AnyScale, $sign> {
    /// The whole number `value` at scale 0.
    #[cfg_attr(creusot, ensures(result.value38() == value@ * pow10_spec(38)
        && result.scale_log() == 0))]
    fn from(value: $t) -> Self {
        int_fixed(value)
    }
}

impl<const N: i8, $($generics)*> TryFrom<$t> for FixedPoint<AtScale<N>, $sign> {
    type Error = RescaleRejection;

    /// The whole number `value` at the scale `N`, exactly: `Overflow` when
    /// its units do not fit, `Inexact` at a negative scale when it is not a
    /// multiple of `10^-N`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(r) => r.value38() == value@ * pow10_spec(38),
        Err(RescaleRejection::Overflow(_)) => true,
        Err(RescaleRejection::Inexact(_)) => AtScale::<N>.scale_log() < 0,
    }))]
    fn try_from(value: $t) -> Result<Self, RescaleRejection> {
        int_fixed_at(value)
    }
}
    };
}

// The unsigned integers into a number of either sign, every integer into a
// signed number. (A signed integer into an unsigned number has no impl.)
from_integer!(S, [S: Sign], u8, u16, u32, u64, u128, usize);
from_integer!(Signed, [], i8, i16, i32, i64, i128, isize);

macro_rules! into_integer {
    ($($t:ty),*) => {$(
impl<Sc: Scale, S: Sign> TryFrom<FixedPoint<Sc, S>> for $t {
    type Error = RescaleRejection;

    /// The value as this integer type, exactly: `Inexact` when it has a
    /// fractional part (round first, with `round::<AtScale<0>>`), `Overflow`
    /// when it does not fit (a negative value into an unsigned type
    /// included; for a signed type, a magnitude above `MAX`).
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ * pow10_spec(38) == value.value38(),
        Err(_) => true,
    }))]
    fn try_from(value: FixedPoint<Sc, S>) -> Result<$t, RescaleRejection> {
        whole_fixed(value)
    }
}

impl<S: Sign> TryFrom<Rational<S>> for $t {
    type Error = RescaleRejection;

    /// The value as this integer type, exactly: `Inexact` exactly when it is
    /// not whole, `Overflow` when it does not fit.
    #[cfg_attr(creusot, ensures(match result {
        Ok(n) => n@ == value.snum_log() && value.den_log() == 1,
        Err(RescaleRejection::Inexact(_)) => value.den_log() != 1,
        Err(RescaleRejection::Overflow(_)) => value.den_log() == 1,
    }))]
    fn try_from(value: Rational<S>) -> Result<$t, RescaleRejection> {
        whole_rational(value)
    }
}
    )*};
}

into_integer!(
    u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize
);
