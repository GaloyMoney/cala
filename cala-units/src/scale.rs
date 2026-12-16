//! The scale parameter of a fixed-point number: in the type ([`AtScale`]) or
//! on the instance ([`AnyScale`]).
//!
//! The scale is the number of decimal digits after the point: a value at scale
//! `s` is a whole count of `10^-s`. It is signed. Scale 2 counts hundredths,
//! scale 0 whole units and scale -3 thousands. Every scale lies in `-38..=38`.

use crate::ScaleOutOfRange;

#[cfg(creusot)]
use crate::spec::max_int;
#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*};

/// The finest scale: 38 digits after the point, the most a `u128` holds.
pub const MAX_SCALE: i8 = 38;

/// The coarsest scale: whole multiples of `10^38`.
pub const MIN_SCALE: i8 = -38;

mod sealed {
    // Under `cargo creusot` a scale marker has a model, so that equality of
    // a type generic over the scale (`Remainder<T>`) can be stated.
    #[cfg(creusot)]
    pub trait Sealed: creusot_std::model::DeepModel {}
    #[cfg(not(creusot))]
    pub trait Sealed {}
    impl<const N: i8> Sealed for super::AtScale<N> {}
    impl Sealed for super::AnyScale {}
    impl Sealed for super::UnitScale {}
    impl<const X: u8> Sealed for super::SubUnitScale<X> {}
}

/// Where the scale of a fixed-point number lives, named by where it comes
/// from. Implemented by [`AtScale`] (the type), [`AnyScale`] (the value) and
/// [`UnitScale`] (the unit, at run time) only.
///
/// | Mode | The scale comes from | Who can build a number at it |
/// |---|---|---|
/// | `AtScale<N>` | the type | anyone |
/// | `AnyScale` | the value | anyone, at any scale |
/// | `UnitScale` | the unit, at run time | only a constructor that reads it from the unit |
pub trait Scale: sealed::Sealed + Copy + 'static + crate::ValueBounds {
    /// The scale when it is in the type; `None` when it is on the instance.
    const STATIC: Option<i8>;

    /// The value of this scale for each scale `0..=38`, for the literal
    /// macros; `None` where a literal cannot choose it.
    #[doc(hidden)]
    const LITERAL_MARKERS: Option<[Self; 39]>;

    /// The scale, in logic. Always in `-38..=38` for a value that exists (see
    /// [`Scale::scale`]).
    #[cfg(creusot)]
    #[logic]
    fn scale_log(self) -> Int;

    /// The scale.
    #[cfg_attr(creusot, ensures(result@ == self.scale_log() && -38 <= result@ && result@ <= 38))]
    fn scale(self) -> i8;

    /// The finer of two scales: the scale of a sum or a difference.
    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn finer(self, other: Self) -> Self;
}

/// The scale `N`, fixed by the type. `N` must lie in `-38..=38`; a type with
/// another `N` does not build once a value of it is made.
///
/// ```compile_fail
/// use cala_units::DecimalAt;
/// let _ = DecimalAt::<39>::from_unscaled(1);
/// ```
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct AtScale<const N: i8>;

impl<const N: i8> AtScale<N> {
    /// Compile-time bounds check, evaluated where a value of a type at scale
    /// `N` is made.
    #[cfg_attr(creusot, trusted)]
    pub(crate) const VALID: () = assert!(
        N >= MIN_SCALE && N <= MAX_SCALE,
        "a scale must lie in -38..=38"
    );

    /// `N`, clamped to `-38..=38`. The compile-time check makes the clamp
    /// unreachable in a built program; proofs rely on the range.
    #[cfg_attr(creusot, ensures(result@ == AtScale::<N>.scale_log()))]
    pub(crate) const fn clamped() -> i8 {
        if N < MIN_SCALE {
            MIN_SCALE
        } else if N > MAX_SCALE {
            MAX_SCALE
        } else {
            N
        }
    }
}

impl<const N: i8> Scale for AtScale<N> {
    // Opaque to proofs, as every constant built from a `const fn` is; proofs
    // use `scale`.
    #[cfg_attr(creusot, trusted)]
    const STATIC: Option<i8> = Some(Self::clamped());

    #[cfg_attr(creusot, trusted)]
    const LITERAL_MARKERS: Option<[Self; 39]> = Some([AtScale; 39]);

    #[cfg(creusot)]
    #[logic(open)]
    fn scale_log(self) -> Int {
        pearlite! { if N@ < -38 { -38 } else if N@ > 38 { 38 } else { N@ } }
    }

    #[cfg_attr(creusot, ensures(result@ == self.scale_log() && -38 <= result@ && result@ <= 38))]
    fn scale(self) -> i8 {
        Self::clamped()
    }

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn finer(self, other: Self) -> Self {
        // Both are `AtScale<N>`: the same scale.
        let _ = other;
        self
    }
}

/// A scale fixed by the type: [`AtScale`]. Its one value is available
/// without an instance.
pub trait StaticScale: Scale {
    /// The one value, in logic.
    #[cfg(creusot)]
    #[logic]
    fn marker_log() -> Self;

    /// The one value.
    #[cfg_attr(creusot, ensures(result == Self::marker_log()))]
    fn marker() -> Self;
}

impl<const N: i8> StaticScale for AtScale<N> {
    #[cfg(creusot)]
    #[logic(open)]
    fn marker_log() -> Self {
        AtScale
    }

    #[cfg_attr(creusot, ensures(result == Self::marker_log()))]
    fn marker() -> Self {
        AtScale
    }
}

/// A scale carried by the value, in `-38..=38`.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct AnyScale(i8);

#[cfg(creusot)]
impl Invariant for AnyScale {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { -38 <= self.scale_log() && self.scale_log() <= 38 }
    }
}

impl AnyScale {
    /// Scale 0, in logic.
    #[cfg(creusot)]
    #[logic]
    #[ensures(result.scale_log() == 0)]
    pub fn zero_log() -> Self {
        pearlite! { AnyScale(0i8) }
    }

    /// Scale 0: the natural scale marker of a unit with no grain. Public for
    /// the `Unit` impl that `define_unit!` writes in another crate.
    #[doc(hidden)]
    #[cfg_attr(creusot, ensures(result == AnyScale::zero_log()))]
    pub const fn zero_scale() -> Self {
        Self(0)
    }

    /// The scale `scale`. `ScaleOutOfRange` exactly when it is outside
    /// `-38..=38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.scale_log() == scale@,
        Err(_) => scale@ < -38 || scale@ > 38,
    }))]
    pub const fn try_new(scale: i8) -> Result<Self, ScaleOutOfRange> {
        if scale < MIN_SCALE || scale > MAX_SCALE {
            Err(ScaleOutOfRange)
        } else {
            Ok(Self(scale))
        }
    }

    /// The scale `scale`, already known to lie in `-38..=38`.
    #[cfg_attr(creusot, requires(-38 <= scale@ && scale@ <= 38))]
    #[cfg_attr(creusot, ensures(result.scale_log() == scale@))]
    pub(crate) const fn from_raw(scale: i8) -> Self {
        Self(scale)
    }

    /// Every scale `0..=38`, in order, for the literal macros.
    #[cfg_attr(creusot, trusted)]
    const fn all_literal() -> [Self; 39] {
        let mut all = [Self(0); 39];
        let mut i: u8 = 0;
        while i < 39 {
            #[allow(clippy::indexing_slicing, clippy::cast_possible_wrap)]
            {
                all[i as usize] = Self(i as i8);
            }
            i = match i.checked_add(1) {
                Some(next) => next,
                None => return all,
            };
        }
        all
    }

    /// The scale of a value at a non-negative exponent of at most 38.
    #[cfg_attr(creusot, requires(exponent@ <= 38))]
    #[cfg_attr(creusot, ensures(result.scale_log() == exponent@))]
    // `exponent <= 38`, so the cast keeps the value; Creusot proves it.
    #[allow(clippy::cast_possible_wrap)]
    pub(crate) const fn from_exponent(exponent: u8) -> Self {
        Self(exponent as i8)
    }
}

impl Scale for AnyScale {
    const STATIC: Option<i8> = None;

    #[cfg_attr(creusot, trusted)]
    const LITERAL_MARKERS: Option<[Self; 39]> = Some(AnyScale::all_literal());

    #[cfg(creusot)]
    #[logic]
    fn scale_log(self) -> Int {
        pearlite! { self.0@ }
    }

    #[cfg_attr(creusot, ensures(result@ == self.scale_log() && -38 <= result@ && result@ <= 38))]
    fn scale(self) -> i8 {
        self.0
    }

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn finer(self, other: Self) -> Self {
        if self.0 >= other.0 { self } else { other }
    }
}

/// The scale of a sum or difference of a number at `Self` and one at `Rhs`:
/// the finer of the two, wherever the types can say which.
///
/// | `Self` | `Rhs` | `Out` |
/// |---|---|---|
/// | `AtScale<N>` | `AtScale<N>` | `AtScale<N>` |
/// | `UnitScale` | `UnitScale` | `UnitScale` |
/// | `SubUnitScale<X>` | `SubUnitScale<X>` | `SubUnitScale<X>` |
/// | `UnitScale` | `SubUnitScale<X>` (either order) | `SubUnitScale<X>` |
/// | `AnyScale` | `AnyScale` or any other (either order) | `AnyScale`, at the finer scale |
///
/// Two different static scales (`AtScale<2>` with `AtScale<6>`, a static
/// scale with a unit-dictated one, two sub-unit offsets) do not join: stable
/// Rust cannot compute the finer of two const parameters in a type. Convert
/// one side first with the exact `rescale`, the target taken from the
/// type, then add:
///
/// ```
/// use cala_units::{currencies::Usd, Money, Quantity, DecimalAt};
/// let cents = Money::<Usd>::from_minor(150);
/// let micros = Quantity::new(DecimalAt::<6>::from_unscaled(1), Usd);
/// let fine: Money<Usd, DecimalAt<6>> = cents.rescale().unwrap();
/// assert_eq!(fine.checked_add(micros).unwrap().number().unscaled(), 1_500_001);
/// ```
///
/// ```compile_fail
/// use cala_units::{currencies::Usd, Money, Quantity, DecimalAt};
/// let cents = Money::<Usd>::from_minor(150);
/// let micros = Quantity::new(DecimalAt::<6>::from_unscaled(1), Usd);
/// let _ = cents.checked_add(micros);
/// ```
pub trait Join<Rhs: Scale>: Scale {
    /// The scale of the result.
    type Out: Scale;

    /// The finer of the two scales.
    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn join(self, other: Rhs) -> Self::Out;
}

impl<const N: i8> Join<AtScale<N>> for AtScale<N> {
    type Out = AtScale<N>;

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn join(self, other: AtScale<N>) -> AtScale<N> {
        self.finer(other)
    }
}

impl<const X: u8> Join<SubUnitScale<X>> for SubUnitScale<X> {
    type Out = SubUnitScale<X>;

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn join(self, other: SubUnitScale<X>) -> SubUnitScale<X> {
        self.finer(other)
    }
}

impl Join<UnitScale> for UnitScale {
    type Out = UnitScale;

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn join(self, other: UnitScale) -> UnitScale {
        self.finer(other)
    }
}

impl<const X: u8> Join<SubUnitScale<X>> for UnitScale {
    type Out = SubUnitScale<X>;

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn join(self, other: SubUnitScale<X>) -> SubUnitScale<X> {
        if other.0 >= self.0 {
            other
        } else {
            SubUnitScale(self.0)
        }
    }
}

impl<const X: u8> Join<UnitScale> for SubUnitScale<X> {
    type Out = SubUnitScale<X>;

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn join(self, other: UnitScale) -> SubUnitScale<X> {
        if self.0 >= other.0 {
            self
        } else {
            SubUnitScale(other.0)
        }
    }
}

/// The finer of two scales, on the instance.
#[cfg_attr(creusot, requires(-38 <= a@ && a@ <= 38 && -38 <= b@ && b@ <= 38))]
#[cfg_attr(creusot, ensures(result.scale_log() == max_int(a@, b@)))]
fn finer_any(a: i8, b: i8) -> AnyScale {
    if a >= b { AnyScale(a) } else { AnyScale(b) }
}

macro_rules! join_any {
    ($ty:ty, [$($generics:tt)*]) => {
        impl<$($generics)*> Join<$ty> for AnyScale {
            type Out = AnyScale;

            #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
            fn join(self, other: $ty) -> AnyScale {
                finer_any(self.scale(), other.scale())
            }
        }

        impl<$($generics)*> Join<AnyScale> for $ty {
            type Out = AnyScale;

            #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
            fn join(self, other: AnyScale) -> AnyScale {
                finer_any(self.scale(), other.scale())
            }
        }
    };
}

join_any!(AtScale<N>, [const N: i8]);
join_any!(UnitScale, []);
join_any!(SubUnitScale<X>, [const X: u8]);

impl Join<AnyScale> for AnyScale {
    type Out = AnyScale;

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn join(self, other: AnyScale) -> AnyScale {
        self.finer(other)
    }
}

/// A scale anyone can build a number at: [`AtScale`] and [`AnyScale`], not
/// [`UnitScale`]. Only a number at such a scale pairs with a unit through
/// `Quantity::new`, and only such a scale marker is handed out.
pub trait OpenScale: Scale {}

impl<const N: i8> OpenScale for AtScale<N> {}
impl OpenScale for AnyScale {}

/// A scale a unit can dictate as its grain: [`AtScale`] (a static unit) and
/// [`UnitScale`] (a unit chosen at run time). A unit whose natural scale is
/// one of these can be rounded to it (`round` and `rescale` with the natural
/// scale as the target); a unit whose natural scale is [`AnyScale`] has no
/// grain and no such target.
///
/// A grain joins itself (`Join<Self, Out = Self>`), so code generic over a
/// currency adds two amounts of it.
pub trait GrainScale: Scale + Join<Self, Out = Self> {}

impl<const N: i8> GrainScale for AtScale<N> {}
impl GrainScale for UnitScale {}

/// A scale interest can be accrued at: [`AtScale`] (fixed by the type),
/// [`SubUnitScale`] (the currency's minor scale plus an offset) and
/// [`AnyScale`] (chosen at run time). Two amounts at such a scale add to an
/// amount at it.
pub trait AccrualScale: Scale + Join<Self, Out = Self> {
    /// Two markers of this scale with the same scale are the same marker. True
    /// of every impl; the proofs of a sum use it to say the sum keeps the marker.
    #[cfg(creusot)]
    #[logic]
    #[ensures(a.scale_log() == b.scale_log() ==> a == b)]
    fn same_scale_same_marker(a: Self, b: Self) -> bool;
}

impl<const N: i8> AccrualScale for AtScale<N> {
    #[cfg(creusot)]
    #[logic(open)]
    #[ensures(a.scale_log() == b.scale_log() ==> a == b)]
    fn same_scale_same_marker(a: Self, b: Self) -> bool {
        true
    }
}

impl<const X: u8> AccrualScale for SubUnitScale<X> {
    #[cfg(creusot)]
    #[logic(open)]
    #[ensures(a.scale_log() == b.scale_log() ==> a == b)]
    fn same_scale_same_marker(a: Self, b: Self) -> bool {
        true
    }
}

impl AccrualScale for AnyScale {
    #[cfg(creusot)]
    #[logic(open)]
    #[ensures(a.scale_log() == b.scale_log() ==> a == b)]
    fn same_scale_same_marker(a: Self, b: Self) -> bool {
        true
    }
}

/// The scale a unit chosen at run time dictates, carried on the instance:
/// stored as [`AnyScale`] is, a scale in `-38..=38`. A number at this scale
/// exists only as the number of a quantity whose unit dictated it (the
/// minor scale of an [`AnyCurrency`](crate::AnyCurrency)): there is no public
/// constructor, and no marker of it is handed out.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct UnitScale(i8);

#[cfg(creusot)]
impl Invariant for UnitScale {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { -38 <= self.scale_log() && self.scale_log() <= 38 }
    }
}

impl UnitScale {
    /// The scale `scale`, read from a unit; in `-38..=38`.
    #[cfg_attr(creusot, requires(-38 <= scale@ && scale@ <= 38))]
    #[cfg_attr(creusot, ensures(result.scale_log() == scale@))]
    #[cfg_attr(not(feature = "serde"), allow(dead_code))]
    pub(crate) const fn from_raw(scale: i8) -> Self {
        Self(scale)
    }

    /// The minor scale of `code`, in logic.
    #[cfg(creusot)]
    #[logic]
    #[ensures(result.scale_log() == code.table_scale_log())]
    pub fn from_table_log(code: crate::CurrencyCode) -> Self {
        Self(code.table_scale_i8_log())
    }

    /// The minor scale of `code`.
    #[cfg_attr(creusot, ensures(result == UnitScale::from_table_log(code)))]
    pub(crate) fn of_code(code: crate::CurrencyCode) -> Self {
        Self(code.minor_scale())
    }
}

impl Scale for UnitScale {
    const STATIC: Option<i8> = None;

    #[cfg_attr(creusot, trusted)]
    const LITERAL_MARKERS: Option<[Self; 39]> = None;

    #[cfg(creusot)]
    #[logic]
    fn scale_log(self) -> Int {
        pearlite! { self.0@ }
    }

    #[cfg_attr(creusot, ensures(result@ == self.scale_log() && -38 <= result@ && result@ <= 38))]
    fn scale(self) -> i8 {
        self.0
    }

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn finer(self, other: Self) -> Self {
        if self.0 >= other.0 { self } else { other }
    }
}

/// The unit's natural scale plus `X` places: millicents for USD at `X = 3`,
/// millisatoshis for BTC. Resolved at run time from the unit (so it works
/// alike for a static currency and for an `AnyCurrency`) and stored on the
/// instance, as [`UnitScale`] is. Like it, it has no public constructor and
/// no marker of it is handed out: a number at this scale exists only as the
/// number of a quantity whose unit resolved it. Only a unit with a grain
/// (`NaturalScale: GrainScale`) resolves it; natural + `X` outside
/// `-38..=38` is `ScaleOutOfRange` where the quantity is built.
///
/// cala adds no alias for it; an application declares its own, such as
/// `type SubMinorUnits<C> = Money<C, FixedPoint<SubUnitScale<10>>>`.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct SubUnitScale<const X: u8>(i8);

#[cfg(creusot)]
impl<const X: u8> Invariant for SubUnitScale<X> {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { -38 <= self.scale_log() && self.scale_log() <= 38 }
    }
}

impl<const X: u8> SubUnitScale<X> {
    /// Refuses at build time an offset some currency could not take: a currency's
    /// minor scale is at most `MAX_MINOR_SCALE` and a scale at most `MAX_SCALE`.
    #[cfg_attr(creusot, trusted)]
    pub(crate) const FITS_EVERY_CURRENCY: () = assert!(
        X <= (MAX_SCALE - crate::MAX_MINOR_SCALE) as u8,
        "a sub-unit offset used for every currency is at most 12"
    );

    /// The sub-unit scale of a currency whose minor scale is `minor`. Total: an
    /// offset above 12, which `FITS_EVERY_CURRENCY` refuses at build time, is
    /// taken as zero.
    #[cfg_attr(creusot, requires(0 <= minor@ && minor@ <= 26))]
    #[cfg_attr(creusot, ensures(
        (X@ <= 12 ==> result.scale_log() == minor@ + X@)
        && minor@ <= result.scale_log() && result.scale_log() <= 38
    ))]
    // `X <= 12` and `minor <= 26`: the sum and the cast cannot overflow, and
    // Creusot proves it.
    #[allow(clippy::arithmetic_side_effects, clippy::cast_possible_wrap)]
    pub(crate) fn of_minor_scale(minor: i8) -> Self {
        let () = Self::FITS_EVERY_CURRENCY;
        if X > 12 {
            Self(minor)
        } else {
            Self(minor + X as i8)
        }
    }

    /// The unit's natural scale `natural` plus `X`. `ScaleOutOfRange` exactly
    /// when the sum is outside `-38..=38`.
    #[cfg_attr(creusot, requires(-38 <= natural@ && natural@ <= 38))]
    #[cfg_attr(creusot, ensures(match result {
        Ok(s) => s.scale_log() == natural@ + X@,
        Err(_) => natural@ + X@ > 38,
    }))]
    // `X` is checked to be at most 76 before the cast.
    #[allow(clippy::cast_possible_wrap)]
    pub(crate) fn resolve_from(natural: i8) -> Result<Self, ScaleOutOfRange> {
        if X > 76 {
            return Err(ScaleOutOfRange);
        }
        let offset = X as i8;
        match natural.checked_add(offset) {
            Some(scale) => {
                if scale > MAX_SCALE {
                    Err(ScaleOutOfRange)
                } else {
                    Ok(Self(scale))
                }
            }
            None => Err(ScaleOutOfRange),
        }
    }
}

impl<const X: u8> Scale for SubUnitScale<X> {
    const STATIC: Option<i8> = None;

    #[cfg_attr(creusot, trusted)]
    const LITERAL_MARKERS: Option<[Self; 39]> = None;

    #[cfg(creusot)]
    #[logic]
    fn scale_log(self) -> Int {
        pearlite! { self.0@ }
    }

    #[cfg_attr(creusot, ensures(result@ == self.scale_log() && -38 <= result@ && result@ <= 38))]
    fn scale(self) -> i8 {
        self.0
    }

    #[cfg_attr(creusot, ensures(result.scale_log() == max_int(self.scale_log(), other.scale_log())))]
    fn finer(self, other: Self) -> Self {
        if self.0 >= other.0 { self } else { other }
    }
}

impl<const X: u8> From<SubUnitScale<X>> for AnyScale {
    #[cfg_attr(creusot, ensures(result.scale_log() == scale.scale_log()))]
    fn from(scale: SubUnitScale<X>) -> Self {
        Self(scale.scale())
    }
}

impl From<UnitScale> for AnyScale {
    #[cfg_attr(creusot, ensures(result.scale_log() == scale.scale_log()))]
    fn from(scale: UnitScale) -> Self {
        Self(scale.scale())
    }
}

impl<const N: i8> From<AtScale<N>> for AnyScale {
    #[cfg_attr(creusot, ensures(result.scale_log() == scale.scale_log()))]
    fn from(scale: AtScale<N>) -> Self {
        Self(scale.scale())
    }
}

// ------------------------------------------------------------------ models
//
// Under `cargo creusot` the derives of `PartialEq` are off; each marker is
// modelled by the scale it carries (a static scale has one value).

#[cfg(creusot)]
impl<const N: i8> creusot_std::model::DeepModel for AtScale<N> {
    type DeepModelTy = ();

    #[logic(open)]
    fn deep_model(self) {}
}

#[cfg(creusot)]
impl creusot_std::model::DeepModel for AnyScale {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.scale_log()
    }
}

#[cfg(creusot)]
impl creusot_std::model::DeepModel for UnitScale {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.scale_log()
    }
}

#[cfg(creusot)]
impl<const X: u8> creusot_std::model::DeepModel for SubUnitScale<X> {
    type DeepModelTy = Int;

    #[logic(open)]
    fn deep_model(self) -> Int {
        self.scale_log()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Currency, CurrencyCode};

    #[test]
    fn the_total_resolver_agrees_with_the_fallible_one() {
        for code in [
            CurrencyCode::USD,
            CurrencyCode::Jpy,
            CurrencyCode::Kwd,
            CurrencyCode::Usdc,
            CurrencyCode::BTC,
            CurrencyCode::Eth,
        ] {
            let minor = code.minor_marker().scale();
            assert_eq!(
                SubUnitScale::<4>::of_minor_scale(minor).scale(),
                SubUnitScale::<4>::resolve_from(minor).unwrap().scale()
            );
            assert_eq!(
                SubUnitScale::<12>::of_minor_scale(minor).scale(),
                SubUnitScale::<12>::resolve_from(minor).unwrap().scale()
            );
            assert_eq!(SubUnitScale::<0>::of_minor_scale(minor).scale(), minor);
        }
    }
}
