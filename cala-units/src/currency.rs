//! Currency codes, currencies known at compile time, and the [`Currency`]
//! trait over both.

use core::fmt;
use core::str::FromStr;

use crate::{GrainScale, ParseRejection, Unit, UnitMismatch, UnitScale, raw::pow10};

#[cfg(creusot)]
use crate::{Scale, spec::pow10_spec};

pub use crate::currency_table::CurrencyCode;

#[cfg(creusot)]
use creusot_std::{
    logic::Int,
    macros::{ensures, logic, proof_assert, trusted},
    model::DeepModel,
};

/// Generates [`CurrencyCode`] from the rows in `currency_table.rs`: one
/// variant per row, with its code, minor exponent and [`CurrencyKind`].
macro_rules! currency_codes {
    ($($variant:ident, $code:literal, $exponent:literal, $kind:ident;)+) => {
        /// A currency code: one of the ISO 4217 and crypto codes in
        /// `currency_table.rs`, which is what cala accepted before
        /// `cala-units`.
        ///
        /// The only way to build a code from text is the fallible parser
        /// ([`FromStr`](core::str::FromStr), `TryFrom<&str>`). Matching is
        /// exact and case-sensitive: `"usd"` is rejected.
        ///
        /// The variants are declared in code order, so the derived order is
        /// the order of the codes.
        // Under Creusot the deep model is the discriminant and `PartialEq`
        // compares discriminants, proved against that model. Creusot's
        // derived `PartialEq` matches every pair of variants, which does not
        // verify for a table this size. A normal build uses the standard
        // derives; `Ord` and `Hash` are not used by any proof, so they exist
        // only in a normal build.
        #[derive(Clone, Copy, Eq)]
        #[cfg_attr(not(creusot), derive(PartialEq, PartialOrd, Ord, Hash))]
        #[repr(u8)]
        pub enum CurrencyCode {
            $(
                #[doc = concat!("`", $code, "`, minor scale ", stringify!($exponent), ".")]
                $variant,
            )+
        }

        #[cfg(creusot)]
        use creusot_std::{logic::Int, macros::*, model::DeepModel};

        #[cfg(creusot)]
        impl DeepModel for CurrencyCode {
            type DeepModelTy = Int;

            #[logic(open)]
            fn deep_model(self) -> Int {
                pearlite! { (self as u8)@ }
            }
        }

        #[cfg(creusot)]
        impl PartialEq for CurrencyCode {
            #[ensures(result == (self.deep_model() == other.deep_model()))]
            fn eq(&self, other: &Self) -> bool {
                (*self as u8) == (*other as u8)
            }
        }

        impl CurrencyCode {
            /// Every code in the table, in code order.
            pub const ALL: &'static [CurrencyCode] = &[$(CurrencyCode::$variant,)+];

            /// The code as text, e.g. `"USD"`.
            #[cfg_attr(creusot, creusot_std::macros::trusted)]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(CurrencyCode::$variant => $code,)+
                }
            }

            /// The scale of the minor unit as an `i8`, in logic: the table
            /// itself.
            #[cfg(creusot)]
            #[logic(open)]
            pub fn table_scale_i8_log(self) -> i8 {
                pearlite! {
                    match self {
                        $(CurrencyCode::$variant => $exponent,)+
                    }
                }
            }

            /// The scale of the minor unit, in logic.
            #[cfg(creusot)]
            #[logic(open)]
            pub fn table_scale_log(self) -> Int {
                pearlite! { self.table_scale_i8_log()@ }
            }

            /// The scale of the minor unit: 2 for USD, 8 for BTC. Between 0
            /// and 26 for every row.
            #[cfg_attr(creusot, creusot_std::macros::ensures(
                result@ == self.table_scale_log() && 0 <= result@ && result@ <= 26
            ))]
            pub const fn minor_scale(self) -> i8 {
                match self {
                    $(CurrencyCode::$variant => $exponent,)+
                }
            }

            /// Which list the code comes from: ISO 4217 or crypto.
            #[cfg_attr(creusot, creusot_std::macros::trusted)]
            pub const fn kind(self) -> $crate::CurrencyKind {
                match self {
                    $(CurrencyCode::$variant => $crate::CurrencyKind::$kind,)+
                }
            }

            /// The code whose text is exactly `code`.
            #[cfg_attr(creusot, creusot_std::macros::trusted)]
            pub(crate) fn lookup(code: &str) -> Option<CurrencyCode> {
                match code {
                    $($code => Some(CurrencyCode::$variant),)+
                    _ => None,
                }
            }
        }
    };
}
pub(crate) use currency_codes;

impl CurrencyCode {
    /// US dollar.
    pub const USD: Self = Self::Usd;
    /// Bitcoin.
    pub const BTC: Self = Self::Btc;

    /// Whether the code is in ISO 4217. That list holds national currencies
    /// and also precious metals (`XAU`), fund and special drawing units
    /// (`XDR`) and test codes (`XTS`, `XXX`), so it is not the same as
    /// "fiat"; a caller that means fiat narrows it further.
    #[cfg_attr(creusot, trusted)]
    pub const fn is_iso4217(self) -> bool {
        matches!(self.kind(), CurrencyKind::Iso4217)
    }

    /// The supply cap in minor units, in logic, by the code's deep model so
    /// that it carries over through [`Currency::code`].
    #[cfg(creusot)]
    #[logic(open)]
    pub fn max_supply_log(self) -> Option<Int> {
        pearlite! {
            if self.deep_model() == CurrencyCode::Btc.deep_model() {
                Some(2_100_000_000_000_000)
            } else {
                None
            }
        }
    }

    /// The largest amount of the currency that can exist, in its minor units,
    /// where a cap is known: 21 000 000 BTC (2 100 000 000 000 000 satoshis).
    /// `None` means no cap is known, not that the supply is unbounded. An
    /// amount equal to the cap is within it.
    #[cfg_attr(creusot, ensures(match result {
        Some(max) => self.max_supply_log() == Some(max@),
        None => self.max_supply_log() == None,
    }))]
    pub const fn max_supply(self) -> Option<u128> {
        match self {
            CurrencyCode::Btc => Some(2_100_000_000_000_000),
            _ => None,
        }
    }

    /// Whether `units` minor units are more than [`CurrencyCode::max_supply`].
    /// `false` when no cap is known.
    #[cfg_attr(creusot, ensures(result == match self.max_supply_log() {
        Some(max) => units@ > max,
        None => false,
    }))]
    pub const fn exceeds_max_supply(self, units: u128) -> bool {
        match self.max_supply() {
            Some(max) => units > max,
            None => false,
        }
    }

    /// Whether the code is a crypto currency.
    #[cfg_attr(creusot, trusted)]
    pub const fn is_crypto(self) -> bool {
        matches!(self.kind(), CurrencyKind::Crypto)
    }

    /// How many minor units make one major unit: `10^minor_scale`, e.g. 100
    /// for USD and 100 000 000 for BTC. Never overflows: every scale in the
    /// table is at most 26.
    #[cfg_attr(creusot, ensures(result@ == pow10_spec(self.table_scale_log())))]
    pub fn minor_units_per_major(self) -> u128 {
        // `minor_scale` is between 0 and 26 and `pow10` covers up to 38, so
        // the fallback is never taken: the contract is proved for it too.
        pow10(self.minor_scale().unsigned_abs()).unwrap_or(1)
    }
}

/// Which list a [`CurrencyCode`] comes from.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
pub enum CurrencyKind {
    /// ISO 4217: national currencies, metals, fund and test codes.
    Iso4217,
    /// A crypto currency.
    Crypto,
}

impl FromStr for CurrencyCode {
    type Err = ParseRejection;

    #[cfg_attr(creusot, trusted)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match Self::lookup(s) {
            Some(code) => Ok(code),
            None => Err(ParseRejection::InvalidCurrencyCode),
        }
    }
}

impl TryFrom<&str> for CurrencyCode {
    type Error = ParseRejection;

    #[cfg_attr(creusot, trusted)]
    fn try_from(s: &str) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl TryFrom<String> for CurrencyCode {
    type Error = ParseRejection;

    #[cfg_attr(creusot, trusted)]
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl fmt::Display for CurrencyCode {
    #[cfg_attr(creusot, trusted)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for CurrencyCode {
    #[cfg_attr(creusot, trusted)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CurrencyCode({})", self.as_str())
    }
}

impl AsRef<str> for CurrencyCode {
    #[cfg_attr(creusot, trusted)]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// What every scale, sign and unit type also is (it is a supertrait of
/// [`Scale`](crate::Scale), [`Sign`](crate::Sign) and [`Unit`]), so that a
/// value holding one can be compared, hashed, printed and sent between
/// threads: `Eq`, `Hash`, `Debug`, `Send` and `Sync`. Implemented for every
/// type that has them.
///
/// Under `cargo creusot` the trait requires nothing: no proof uses these, and
/// [`CurrencyCode`] has its hash and order only in a normal build.
#[cfg(not(creusot))]
pub trait ValueBounds: Eq + core::hash::Hash + fmt::Debug + Send + Sync {}

#[cfg(not(creusot))]
impl<T: Eq + core::hash::Hash + fmt::Debug + Send + Sync> ValueBounds for T {}

/// See the normal-build definition: under `cargo creusot` it requires nothing.
#[cfg(creusot)]
pub trait ValueBounds {}

#[cfg(creusot)]
impl<T> ValueBounds for T {}

/// With the `serde` feature, every currency has the serde form of a unit
/// ([`UnitWire`](crate::UnitWire)), so a type generic over `C: Currency` can
/// derive serde.
#[cfg(feature = "serde")]
pub trait CurrencySerde: crate::UnitWire {}

#[cfg(feature = "serde")]
impl<T: crate::UnitWire> CurrencySerde for T {}

/// Without the `serde` feature it requires nothing.
#[cfg(not(feature = "serde"))]
pub trait CurrencySerde {}

#[cfg(not(feature = "serde"))]
impl<T> CurrencySerde for T {}

/// The largest minor scale a currency may have.
pub const MAX_MINOR_SCALE: i8 = 26;

/// A currency known at compile time. Define one with [`define_currency!`](crate::define_currency).
/// Its marker value is [`StaticUnit::INSTANCE`](crate::StaticUnit::INSTANCE). A currency must never
/// implement [`NamedUnit`](crate::NamedUnit): currencies have their own
/// serde forms, which the blanket impl over `NamedUnit` would overlap.
pub trait StaticCurrency: Currency + crate::StaticUnit {
    /// The currency code.
    const CODE: CurrencyCode;
    /// The scale of the minor unit: 2 for USD, 8 for BTC.
    const MINOR_SCALE: i8;
}

/// A currency: the unit of money, fixed by the type or carried at run time.
///
/// Implemented by every [`StaticCurrency`] marker (`Usd`, `Btc`, ...), where
/// the currency is part of the type and mixing two currencies does not
/// compile, and by [`CurrencyCode`] itself ([`AnyCurrency`]), where the
/// currency is a stored value and a mismatch is a rejection. The natural
/// scale of a currency ([`Unit::NaturalScale`]) is its minor scale:
/// `AtScale<2>` for USD, [`UnitScale`](crate::UnitScale) for a runtime
/// currency, so `Money<C>` counts minor units.
pub trait Currency:
    Unit<
        Numeric = crate::NotNumeric,
        NaturalScale: GrainScale
                          + crate::ScaleFor<
            Self,
            Rejection = crate::Overflow,
            RescaleRejection = crate::RescaleRejection,
        >,
    > + CurrencySerde
{
    /// The one value of this type when the currency is fixed by the type;
    /// `None` when it is carried at run time.
    const STATIC: Option<Self>;

    /// The code this currency stands for.
    #[cfg(creusot)]
    #[logic]
    fn code_log(self) -> CurrencyCode;

    /// The scale of the minor unit, in logic.
    #[cfg(creusot)]
    #[logic]
    fn minor_scale_log(self) -> Int;

    /// The scale of the minor unit: 2 for USD, 8 for BTC. Between 0 and 26.
    #[cfg_attr(creusot, ensures(result@ == self.minor_scale_log() && 0 <= result@ && result@ <= 26))]
    fn minor_scale(self) -> i8;

    /// The natural scale marker of the currency, which is its minor scale.
    /// The same value as [`Unit::natural_scale`], which is the one to call;
    /// this one exists for the proofs: its contract adds what only a currency
    /// has, the range `0..=26` and the table row of its code, which make
    /// `of_minor` total.
    #[cfg_attr(creusot, ensures(result == self.natural_scale_log()
        && result.scale_log() == self.minor_scale_log()
        && self.minor_scale_log() == self.code_log().table_scale_log()
        && 0 <= result.scale_log() && result.scale_log() <= 26))]
    fn minor_marker(self) -> Self::NaturalScale;

    /// The code this currency stands for.
    #[cfg_attr(creusot, ensures(result == self.code_log()
        && result.deep_model() == self.code_log().deep_model()))]
    fn code(self) -> CurrencyCode;

    /// The currency for `code`. `UnitMismatch` when this type cannot stand for
    /// `code`: never for [`AnyCurrency`], and for a static currency exactly
    /// when `code` is not its own.
    #[cfg_attr(creusot, ensures(match result {
        Ok(currency) => currency.code_log().deep_model() == code.deep_model(),
        Err(_) => true,
    }))]
    fn from_code(code: CurrencyCode) -> Result<Self, UnitMismatch>;

    /// The largest amount of the currency that can exist, in minor units,
    /// where a cap is known; see [`CurrencyCode::max_supply`].
    #[cfg_attr(creusot, ensures(match result {
        Some(max) => self.code_log().max_supply_log() == Some(max@),
        None => self.code_log().max_supply_log() == None,
    }))]
    fn max_supply(self) -> Option<u128> {
        self.code().max_supply()
    }
}

/// A currency carried at run time: the code itself.
pub type AnyCurrency = CurrencyCode;

impl Unit for CurrencyCode {
    type Numeric = crate::NotNumeric;
    type NaturalScale = UnitScale;

    #[cfg(creusot)]
    #[logic(open)]
    fn natural_scale_log(self) -> UnitScale {
        UnitScale::from_table_log(self)
    }

    #[cfg_attr(creusot, ensures(result == self.natural_scale_log()))]
    fn natural_scale(self) -> UnitScale {
        UnitScale::of_code(self)
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn same_log(self, other: Self) -> bool {
        pearlite! { self.deep_model() == other.deep_model() }
    }

    #[cfg_attr(creusot, ensures(result == self.same_log(other)))]
    fn same_unit(self, other: Self) -> bool {
        self == other
    }
}

impl Currency for CurrencyCode {
    const STATIC: Option<Self> = None;

    #[cfg(creusot)]
    #[logic(open)]
    fn code_log(self) -> CurrencyCode {
        self
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn minor_scale_log(self) -> Int {
        self.table_scale_log()
    }

    #[cfg_attr(creusot, ensures(result@ == self.minor_scale_log() && 0 <= result@ && result@ <= 26))]
    fn minor_scale(self) -> i8 {
        CurrencyCode::minor_scale(self)
    }

    #[cfg_attr(creusot, ensures(result == self.natural_scale_log()
        && result.scale_log() == self.minor_scale_log()
        && self.minor_scale_log() == self.code_log().table_scale_log()
        && 0 <= result.scale_log() && result.scale_log() <= 26))]
    fn minor_marker(self) -> UnitScale {
        // Read through a program call, whose contract gives the range. Only
        // the proof reads it.
        #[allow(unused_variables)]
        let scale = CurrencyCode::minor_scale(self);
        proof_assert!(0 <= scale@ && scale@ <= 26 && scale@ == self.table_scale_log());
        UnitScale::of_code(self)
    }

    #[cfg_attr(creusot, ensures(result == self.code_log()
        && result.deep_model() == self.code_log().deep_model()))]
    fn code(self) -> CurrencyCode {
        self
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(currency) => currency == code,
        Err(_) => false,
    }))]
    fn from_code(code: CurrencyCode) -> Result<Self, UnitMismatch> {
        Ok(code)
    }
}

/// The [`Currency`] and [`StaticCurrency`] impls of [`define_currency!`]:
/// the natural scale is `AtScale<$scale>`, the literal minor scale, which a
/// build-time check compares with the table row.
#[doc(hidden)]
#[macro_export]
macro_rules! __static_currency {
    ($name:ident, $code:path, $scale:literal) => {
        $crate::__static_unit!($name, $crate::NotNumeric, $scale);

        impl $crate::Currency for $name {
            const STATIC: Option<Self> = Some($name);

            #[cfg(creusot)]
            #[::creusot_std::macros::logic(open)]
            fn code_log(self) -> $crate::CurrencyCode {
                $code
            }

            #[cfg(creusot)]
            #[::creusot_std::macros::logic(open)]
            fn minor_scale_log(self) -> ::creusot_std::logic::Int {
                $crate::Scale::scale_log($crate::AtScale::<$scale>)
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(
                result@ == $crate::Currency::minor_scale_log(self) && 0 <= result@ && result@ <= 26))]
            fn minor_scale(self) -> i8 {
                $scale
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(
                result == $crate::Unit::natural_scale_log(self)
                && $crate::Scale::scale_log(result) == $crate::Currency::minor_scale_log(self)
                && $crate::Currency::minor_scale_log(self)
                    == $crate::Currency::code_log(self).table_scale_log()
                && 0 <= $crate::Scale::scale_log(result)
                && $crate::Scale::scale_log(result) <= 26))]
            fn minor_marker(self) -> $crate::AtScale<$scale> {
                $crate::AtScale
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(result == $code
                && ::creusot_std::model::DeepModel::deep_model(result)
                    == ::creusot_std::model::DeepModel::deep_model($code)))]
            fn code(self) -> $crate::CurrencyCode {
                $code
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(match result {
                Ok(_) => ::creusot_std::model::DeepModel::deep_model(code)
                    == ::creusot_std::model::DeepModel::deep_model($code),
                Err(_) => ::creusot_std::model::DeepModel::deep_model(code)
                    != ::creusot_std::model::DeepModel::deep_model($code),
            }))]
            fn from_code(code: $crate::CurrencyCode) -> Result<Self, $crate::UnitMismatch> {
                if code != $code {
                    return Err($crate::UnitMismatch);
                }
                Ok($name)
            }
        }

        impl $crate::StaticUnit for $name {
            const INSTANCE: Self = $name;

            #[cfg(creusot)]
            #[::creusot_std::macros::logic(open)]
            fn instance_log() -> Self {
                $name
            }

            #[cfg_attr(creusot, ::creusot_std::macros::ensures(result == Self::instance_log()))]
            fn instance() -> Self {
                $name
            }
        }

        impl $crate::StaticCurrency for $name {
            const CODE: $crate::CurrencyCode = $code;
            const MINOR_SCALE: i8 = $scale;
        }
    };
}

/// The marker struct of [`define_currency!`], with the traits a currency type
/// has in a normal build.
#[cfg(not(creusot))]
#[doc(hidden)]
#[macro_export]
macro_rules! __currency_marker {
    ($name:ident, $code:path) => {
        #[doc = concat!("The currency `", stringify!($code), "`.")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name;
    };
}

/// The marker struct of [`define_currency!`] under `cargo creusot`: equality,
/// order and hash are not used by any proof.
#[cfg(creusot)]
#[doc(hidden)]
#[macro_export]
macro_rules! __currency_marker {
    ($name:ident, $code:path) => {
        #[doc = concat!("The currency `", stringify!($code), "`.")]
        #[derive(Clone, Copy, Debug)]
        pub struct $name;
    };
}

/// Without the `serde` feature a static currency has no serde form.
#[cfg(not(feature = "serde"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __wire_static {
    ($name:ident) => {};
}

/// Defines a zero-sized currency marker type implementing [`StaticCurrency`]
/// for a [`CurrencyCode`] variant, with its minor scale written out as a
/// literal: its natural scale is `AtScale<scale>`, so `Money<Kwd>` counts
/// thousandths of a dinar. The scale must be the table's; a different one
/// does not compile.
///
/// ```
/// use cala_units::{define_currency, CurrencyCode, StaticCurrency};
/// define_currency!(Kwd, CurrencyCode::Kwd, 3);
/// assert_eq!(Kwd::CODE.as_str(), "KWD");
/// assert_eq!(Kwd::MINOR_SCALE, 3);
/// ```
///
/// A currency that is not in the table does not compile, because its variant
/// does not exist, and neither does a scale that is not the table's:
///
/// ```compile_fail
/// use cala_units::{define_currency, CurrencyCode};
/// define_currency!(Sat, CurrencyCode::Sat, 0);
/// ```
///
/// ```compile_fail
/// use cala_units::{define_currency, CurrencyCode};
/// define_currency!(Kwd, CurrencyCode::Kwd, 2);
/// ```
#[macro_export]
macro_rules! define_currency {
    ($name:ident, $code:path, $scale:literal) => {
        $crate::__currency_marker!($name, $code);
        $crate::__static_currency!($name, $code, $scale);
        $crate::__wire_static!($name);

        const _: () = assert!(
            $scale == $crate::CurrencyCode::minor_scale($code)
                && $scale >= 0
                && $scale <= $crate::MAX_MINOR_SCALE,
            "a currency's minor scale must be its table row, in 0..=26"
        );
    };
}

/// Widely used currencies, predefined: the eight most traded fiat currencies
/// (BIS Triennial Central Bank Survey, 2022), the two largest
/// cryptocurrencies by market capitalisation, and the two largest
/// stablecoins. Define any other currency in the table with
/// [`define_currency!`](crate::define_currency).
pub mod currencies {
    use crate::CurrencyCode;

    crate::define_currency!(Usd, CurrencyCode::Usd, 2);
    crate::define_currency!(Eur, CurrencyCode::Eur, 2);
    crate::define_currency!(Jpy, CurrencyCode::Jpy, 0);
    crate::define_currency!(Gbp, CurrencyCode::Gbp, 2);
    crate::define_currency!(Cny, CurrencyCode::Cny, 2);
    crate::define_currency!(Aud, CurrencyCode::Aud, 2);
    crate::define_currency!(Cad, CurrencyCode::Cad, 2);
    crate::define_currency!(Chf, CurrencyCode::Chf, 2);
    crate::define_currency!(Btc, CurrencyCode::Btc, 8);
    crate::define_currency!(Eth, CurrencyCode::Eth, 18);
    crate::define_currency!(Usdt, CurrencyCode::Usdt, 6);
    crate::define_currency!(Usdc, CurrencyCode::Usdc, 6);
}

#[cfg(test)]
mod tests {
    use super::currencies::*;
    use super::*;

    #[test]
    fn table_is_sorted_without_duplicates() {
        assert_eq!(CurrencyCode::ALL.len(), 189 + 14);
        assert_eq!(core::mem::size_of::<CurrencyCode>(), 1);
        for pair in CurrencyCode::ALL.windows(2) {
            let [a, b] = pair else { unreachable!() };
            assert!(a.as_str().as_bytes() < b.as_str().as_bytes(), "{a} {b}");
            assert!(a < b, "{a} {b}");
        }
    }

    #[test]
    fn kinds_follow_the_source_lists() {
        let iso = CurrencyCode::ALL.iter().filter(|c| c.is_iso4217()).count();
        let crypto = CurrencyCode::ALL.iter().filter(|c| c.is_crypto()).count();
        assert_eq!((iso, crypto), (189, 14));
        for &code in CurrencyCode::ALL {
            assert_ne!(code.is_iso4217(), code.is_crypto(), "{code}");
        }
        assert!(CurrencyCode::USD.is_iso4217());
        assert!(CurrencyCode::Xau.is_iso4217());
        assert!(CurrencyCode::BTC.is_crypto());
        assert_eq!(CurrencyCode::Usdt.kind(), CurrencyKind::Crypto);
    }

    #[test]
    fn btc_supply_cap_is_inclusive() {
        const CAP: u128 = 21_000_000 * 100_000_000;
        assert_eq!(CurrencyCode::BTC.max_supply(), Some(CAP));
        assert_eq!(CurrencyCode::USD.max_supply(), None);
        assert!(!CurrencyCode::BTC.exceeds_max_supply(CAP));
        assert!(CurrencyCode::BTC.exceeds_max_supply(CAP + 1));
        assert!(!CurrencyCode::USD.exceeds_max_supply(u128::MAX));
        assert!(!crate::Money::<currencies::Btc>::from_minor(CAP).exceeds_max_supply());
        assert!(
            crate::Money::<CurrencyCode>::of_minor(CurrencyCode::BTC, CAP + 1).exceeds_max_supply()
        );
        assert!(!crate::Money::<currencies::Usd>::from_minor(u128::MAX).exceeds_max_supply());
        // A finer scale compares by value: one satoshi more, in milli-satoshis.
        let finer = crate::Quantity::new(
            crate::DecimalAt::<11>::from_unscaled((CAP + 1) * 1000),
            currencies::Btc,
        );
        assert!(finer.exceeds_max_supply());
    }

    #[test]
    fn aliases_are_the_amount_types() {
        use crate::aliases::*;
        let cents: UsdCents = crate::Money::<currencies::Usd>::from_minor(5);
        let any: AnyMinorUnits = crate::Money::<CurrencyCode>::of_minor(CurrencyCode::Eur, 5);
        assert_eq!(cents.number().unscaled(), any.number().unscaled());
        let _: (EurCents, GbpPence, Satoshis, SignedAnyMinorUnits) = (
            EurCents::zero(),
            GbpPence::zero(),
            Satoshis::zero(),
            SignedAnyMinorUnits::zero_of(CurrencyCode::BTC),
        );
    }

    #[test]
    fn minor_units_per_major_is_ten_to_the_exponent() {
        assert_eq!(CurrencyCode::USD.minor_units_per_major(), 100);
        assert_eq!(CurrencyCode::BTC.minor_units_per_major(), 100_000_000);
        assert_eq!(CurrencyCode::Jpy.minor_units_per_major(), 1);
        for &code in CurrencyCode::ALL {
            let expected = 10u128.pow(u32::from(code.minor_scale().unsigned_abs()));
            assert_eq!(code.minor_units_per_major(), expected, "{code}");
        }
    }

    #[test]
    fn every_code_round_trips() {
        for &code in CurrencyCode::ALL {
            assert!(matches!(code.as_str().parse::<CurrencyCode>(), Ok(c) if c == code));
            assert!(matches!(CurrencyCode::try_from(code.as_str()), Ok(c) if c == code));
            assert!(matches!(CurrencyCode::try_from(code.as_str().to_owned()), Ok(c) if c == code));
            assert_eq!(code.to_string(), code.as_str());
            assert_eq!(Currency::code(code), code);
        }
    }

    #[test]
    fn rejects_codes_not_in_the_table() {
        for code in [
            "",
            "usd",
            "Usd",
            "USD ",
            " USD",
            "ABCDEFGHI",
            "SATS",
            "XYZ",
            "US",
            "ÜSD",
        ] {
            assert!(
                matches!(
                    code.parse::<CurrencyCode>(),
                    Err(ParseRejection::InvalidCurrencyCode)
                ),
                "{code:?} should be rejected"
            );
        }
    }

    #[test]
    fn equality_order_and_constants() {
        assert_eq!(CurrencyCode::USD, "USD".parse().unwrap());
        assert_eq!(CurrencyCode::USD, CurrencyCode::Usd);
        assert_eq!(CurrencyCode::BTC, CurrencyCode::Btc);
        assert_eq!(CurrencyCode::BTC.as_str(), "BTC");
        assert_ne!(CurrencyCode::USD, CurrencyCode::BTC);
        assert_ne!(CurrencyCode::USD, CurrencyCode::Usdc);
        assert!(CurrencyCode::BTC < CurrencyCode::USD);
        assert!(CurrencyCode::USD < CurrencyCode::Usdc);
        assert_eq!(format!("{:?}", CurrencyCode::USD), "CurrencyCode(USD)");
    }

    #[test]
    fn static_currencies() {
        assert_eq!(Usd::CODE, CurrencyCode::USD);
        assert_eq!(Btc::CODE, CurrencyCode::BTC);
        let defined = [
            (Usd::CODE, Usd::MINOR_SCALE, "USD", 2),
            (Eur::CODE, Eur::MINOR_SCALE, "EUR", 2),
            (Jpy::CODE, Jpy::MINOR_SCALE, "JPY", 0),
            (Gbp::CODE, Gbp::MINOR_SCALE, "GBP", 2),
            (Cny::CODE, Cny::MINOR_SCALE, "CNY", 2),
            (Aud::CODE, Aud::MINOR_SCALE, "AUD", 2),
            (Cad::CODE, Cad::MINOR_SCALE, "CAD", 2),
            (Chf::CODE, Chf::MINOR_SCALE, "CHF", 2),
            (Btc::CODE, Btc::MINOR_SCALE, "BTC", 8),
            (Eth::CODE, Eth::MINOR_SCALE, "ETH", 18),
            (Usdt::CODE, Usdt::MINOR_SCALE, "USDT", 6),
            (Usdc::CODE, Usdc::MINOR_SCALE, "USDC", 6),
        ];
        for (code, exponent, text, expected) in defined {
            assert_eq!(code.as_str(), text);
            assert_eq!(exponent, expected, "{text}");
        }
    }
}
