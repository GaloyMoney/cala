//! Currency codes, currencies known at compile time, and the [`Currency`]
//! trait over both.

use core::fmt;
use core::str::FromStr;

use crate::{CurrencyMismatch, ParseMoneyRejection, raw::pow10};

#[cfg(creusot)]
use crate::spec::pow10_spec;

pub use crate::currency_table::CurrencyCode;

#[cfg(creusot)]
use creusot_std::{
    logic::Int,
    macros::{ensures, logic, pearlite, trusted},
    model::DeepModel,
};

/// Generates [`CurrencyCode`] from the rows in `currency_table.rs`: one
/// variant per row, with its code, minor exponent and [`CurrencyKind`].
macro_rules! currency_codes {
    ($($variant:ident, $code:literal, $exponent:literal, $kind:ident;)+) => {
        /// A currency code: one of the ISO 4217 and crypto codes in
        /// `currency_table.rs`, which is what cala accepted before
        /// `cala-money`.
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
                #[doc = concat!("`", $code, "`, minor exponent ", stringify!($exponent), ".")]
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

            /// The number of decimal places of the minor unit, in logic: the
            /// table itself.
            #[cfg(creusot)]
            #[logic(open)]
            pub fn table_exponent_log(self) -> Int {
                pearlite! {
                    match self {
                        $(CurrencyCode::$variant => $exponent,)+
                    }
                }
            }

            /// The number of decimal places of the minor unit: 2 for USD,
            /// 8 for BTC. At most 26 for every row.
            #[cfg_attr(creusot, creusot_std::macros::ensures(
                result@ == self.table_exponent_log() && result@ <= 26
            ))]
            pub const fn minor_exponent(self) -> u8 {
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

    /// The code as text, e.g. `"USD"`. The same as [`CurrencyCode::as_str`].
    #[cfg_attr(creusot, trusted)]
    pub const fn code(self) -> &'static str {
        self.as_str()
    }

    /// Whether the code is in ISO 4217. That list holds national currencies
    /// and also precious metals (`XAU`), fund and special drawing units
    /// (`XDR`) and test codes (`XTS`, `XXX`), so it is not the same as
    /// "fiat"; a caller that means fiat narrows it further.
    #[cfg_attr(creusot, trusted)]
    pub const fn is_iso4217(self) -> bool {
        matches!(self.kind(), CurrencyKind::Iso4217)
    }

    /// The supply cap in minor units, in logic, by the code's deep model so
    /// that it carries over through [`Currency::currency_code`].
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

    /// How many minor units make one major unit: `10^minor_exponent`, e.g.
    /// 100 for USD and 100 000 000 for BTC. Never overflows: every exponent
    /// in the table is at most 26.
    #[cfg_attr(creusot, ensures(result@ == pow10_spec(self.table_exponent_log())))]
    pub fn minor_units_per_major(self) -> u128 {
        // `minor_exponent` is at most 26 and `pow10` covers up to 38, so the
        // fallback is never taken: the contract is proved for it too.
        pow10(self.minor_exponent()).unwrap_or(1)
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
    type Err = ParseMoneyRejection;

    #[cfg_attr(creusot, trusted)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match Self::lookup(s) {
            Some(code) => Ok(code),
            None => Err(ParseMoneyRejection::InvalidCurrencyCode),
        }
    }
}

impl TryFrom<&str> for CurrencyCode {
    type Error = ParseMoneyRejection;

    #[cfg_attr(creusot, trusted)]
    fn try_from(s: &str) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl TryFrom<String> for CurrencyCode {
    type Error = ParseMoneyRejection;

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

/// What every currency type also is, so that a value holding one can be
/// compared, hashed, printed and sent between threads: `Eq`, `Hash`, `Debug`,
/// `Send` and `Sync`. Implemented for every type that has them.
///
/// Under `cargo creusot` the trait requires nothing: no proof uses these, and
/// [`CurrencyCode`] has its hash and order only in a normal build.
#[cfg(not(creusot))]
pub trait CurrencyBounds: Eq + core::hash::Hash + fmt::Debug + Send + Sync {}

#[cfg(not(creusot))]
impl<T: Eq + core::hash::Hash + fmt::Debug + Send + Sync> CurrencyBounds for T {}

/// See the normal-build definition: under `cargo creusot` it requires nothing.
#[cfg(creusot)]
pub trait CurrencyBounds {}

#[cfg(creusot)]
impl<T> CurrencyBounds for T {}

/// The largest minor exponent a currency may have: an amount can carry 12
/// more digits, and a `u128` holds at most 38.
pub const MAX_MINOR_EXPONENT: u8 = 26;

/// A currency known at compile time. Define one with [`define_currency!`].
pub trait StaticCurrency: Copy + 'static + CurrencyBounds {
    /// The currency code.
    const CODE: CurrencyCode;
    /// The number of decimal places of the minor unit: 2 for USD, 8 for BTC.
    const MINOR_EXPONENT: u8;
    /// The marker value.
    const INSTANCE: Self;
}

/// The currency of an amount: fixed by the type, or carried at run time.
///
/// Implemented by every [`StaticCurrency`] marker (`Usd`, `Btc`, ...), where
/// the currency is part of the type and mixing two currencies does not
/// compile, and by [`CurrencyCode`] itself ([`AnyCurrency`]), where the
/// currency is a stored value and a mismatch is a rejection. A type written
/// once over `C: Currency` serves both.
pub trait Currency: Copy + 'static + CurrencyBounds {
    /// The one value of this type when the currency is fixed by the type;
    /// `None` when it is carried at run time.
    const STATIC: Option<Self>;

    /// The minor exponent when the currency is fixed by the type; `None` when
    /// it is carried at run time. Used for the compile-time bounds check of an
    /// amount type.
    const STATIC_MINOR_EXPONENT: Option<u8>;

    /// The code this currency stands for.
    #[cfg(creusot)]
    #[logic]
    fn code_log(self) -> CurrencyCode;

    /// The number of decimal places of the minor unit, in logic.
    #[cfg(creusot)]
    #[logic]
    fn minor_exponent_log(self) -> Int;

    /// The number of decimal places of the minor unit: 2 for USD, 8 for BTC.
    /// At most 26. For a static currency it is `MINOR_EXPONENT`; for a
    /// runtime one it is the row of the table.
    #[cfg_attr(creusot, ensures(result@ == self.minor_exponent_log() && result@ <= 26))]
    fn minor_exponent(self) -> u8;

    /// The code this currency stands for.
    #[cfg_attr(creusot, ensures(result.deep_model() == self.code_log().deep_model()))]
    fn currency_code(self) -> CurrencyCode;

    /// The currency for `code`. `CurrencyMismatch` when this type cannot stand
    /// for `code`: never for [`AnyCurrency`], and for a static currency exactly
    /// when `code` is not its own.
    #[cfg_attr(creusot, ensures(match result {
        Ok(currency) => currency.code_log().deep_model() == code.deep_model(),
        Err(_) => true,
    }))]
    fn from_code(code: CurrencyCode) -> Result<Self, CurrencyMismatch>;
}

/// A currency carried at run time: the code itself.
pub type AnyCurrency = CurrencyCode;

impl Currency for CurrencyCode {
    const STATIC: Option<Self> = None;
    const STATIC_MINOR_EXPONENT: Option<u8> = None;

    #[cfg(creusot)]
    #[logic(open)]
    fn code_log(self) -> CurrencyCode {
        self
    }

    #[cfg(creusot)]
    #[logic(open)]
    fn minor_exponent_log(self) -> Int {
        self.table_exponent_log()
    }

    #[cfg_attr(creusot, ensures(result@ == self.minor_exponent_log() && result@ <= 26))]
    fn minor_exponent(self) -> u8 {
        CurrencyCode::minor_exponent(self)
    }

    #[cfg_attr(creusot, ensures(result == self))]
    fn currency_code(self) -> CurrencyCode {
        self
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(currency) => currency == code,
        Err(_) => false,
    }))]
    fn from_code(code: CurrencyCode) -> Result<Self, CurrencyMismatch> {
        Ok(code)
    }
}

impl<C: StaticCurrency> Currency for C {
    const STATIC: Option<Self> = Some(C::INSTANCE);
    const STATIC_MINOR_EXPONENT: Option<u8> = Some(C::MINOR_EXPONENT);

    #[cfg(creusot)]
    #[logic(open)]
    fn code_log(self) -> CurrencyCode {
        C::CODE
    }

    // Capped at 26, as the exponent of an amount is. The compile-time check
    // of an amount type rejects a larger one, so the cap never applies in a
    // built program.
    #[cfg(creusot)]
    #[logic(open)]
    fn minor_exponent_log(self) -> Int {
        pearlite! { if C::MINOR_EXPONENT@ > 26 { 26 } else { C::MINOR_EXPONENT@ } }
    }

    #[cfg_attr(creusot, ensures(result@ == self.minor_exponent_log() && result@ <= 26))]
    fn minor_exponent(self) -> u8 {
        if C::MINOR_EXPONENT > MAX_MINOR_EXPONENT {
            MAX_MINOR_EXPONENT
        } else {
            C::MINOR_EXPONENT
        }
    }

    #[cfg_attr(creusot, ensures(result.deep_model() == C::CODE.deep_model()))]
    fn currency_code(self) -> CurrencyCode {
        C::CODE
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(_) => code.deep_model() == C::CODE.deep_model(),
        Err(_) => code.deep_model() != C::CODE.deep_model(),
    }))]
    fn from_code(code: CurrencyCode) -> Result<Self, CurrencyMismatch> {
        if code != C::CODE {
            return Err(CurrencyMismatch);
        }
        Ok(C::INSTANCE)
    }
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

/// Defines a zero-sized currency marker type implementing [`StaticCurrency`]
/// for a [`CurrencyCode`] variant. The minor exponent comes from the table.
///
/// ```
/// use cala_money::{define_currency, CurrencyCode, StaticCurrency};
/// define_currency!(Kwd, CurrencyCode::Kwd);
/// assert_eq!(Kwd::CODE.as_str(), "KWD");
/// assert_eq!(Kwd::MINOR_EXPONENT, 3);
/// ```
///
/// A currency that is not in the table does not compile, because its variant
/// does not exist:
///
/// ```compile_fail
/// use cala_money::{define_currency, CurrencyCode};
/// define_currency!(Sat, CurrencyCode::Sat);
/// ```
///
/// An amount may carry up to 12 digits below the minor unit, and 38 decimal
/// places is the most a `u128` can hold, so a currency whose minor exponent is
/// above 26 does not compile. No row of the table is above 26.
#[macro_export]
macro_rules! define_currency {
    ($name:ident, $code:path) => {
        $crate::__currency_marker!($name, $code);

        impl $crate::StaticCurrency for $name {
            const CODE: $crate::CurrencyCode = $code;
            const MINOR_EXPONENT: u8 = $crate::CurrencyCode::minor_exponent($code);
            const INSTANCE: Self = $name;
        }

        const _: () = assert!(
            <$name as $crate::StaticCurrency>::MINOR_EXPONENT + 12 <= 38,
            "a currency's minor exponent plus 12 must be at most 38"
        );
    };
}

/// Widely used currencies, predefined: the eight most traded fiat currencies
/// (BIS Triennial Central Bank Survey, 2022), the two largest
/// cryptocurrencies by market capitalisation, and the two largest
/// stablecoins. Define any other currency in the table with
/// [`define_currency!`].
pub mod currencies {
    use crate::CurrencyCode;

    crate::define_currency!(Usd, CurrencyCode::Usd);
    crate::define_currency!(Eur, CurrencyCode::Eur);
    crate::define_currency!(Jpy, CurrencyCode::Jpy);
    crate::define_currency!(Gbp, CurrencyCode::Gbp);
    crate::define_currency!(Cny, CurrencyCode::Cny);
    crate::define_currency!(Aud, CurrencyCode::Aud);
    crate::define_currency!(Cad, CurrencyCode::Cad);
    crate::define_currency!(Chf, CurrencyCode::Chf);
    crate::define_currency!(Btc, CurrencyCode::Btc);
    crate::define_currency!(Eth, CurrencyCode::Eth);
    crate::define_currency!(Usdt, CurrencyCode::Usdt);
    crate::define_currency!(Usdc, CurrencyCode::Usdc);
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
        assert!(!crate::Amount::<currencies::Btc>::from_units(CAP).exceeds_max_supply());
        assert!(crate::Amount::<CurrencyCode>::of(CurrencyCode::BTC, CAP + 1).exceeds_max_supply());
        assert!(!crate::Amount::<currencies::Usd>::from_units(u128::MAX).exceeds_max_supply());
    }

    #[test]
    fn aliases_are_the_amount_types() {
        use crate::aliases::*;
        let cents: UsdCents = crate::Amount::<currencies::Usd>::from_units(5);
        let any: AnyMinorUnits = crate::Amount::<CurrencyCode>::of(CurrencyCode::Eur, 5);
        assert_eq!(cents.units(), any.units());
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
            let expected = 10u128.pow(u32::from(code.minor_exponent()));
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
            assert_eq!(code.code(), code.as_str());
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
                    Err(ParseMoneyRejection::InvalidCurrencyCode)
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
        assert_eq!(CurrencyCode::BTC.code(), "BTC");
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
            (Usd::CODE, Usd::MINOR_EXPONENT, "USD", 2),
            (Eur::CODE, Eur::MINOR_EXPONENT, "EUR", 2),
            (Jpy::CODE, Jpy::MINOR_EXPONENT, "JPY", 0),
            (Gbp::CODE, Gbp::MINOR_EXPONENT, "GBP", 2),
            (Cny::CODE, Cny::MINOR_EXPONENT, "CNY", 2),
            (Aud::CODE, Aud::MINOR_EXPONENT, "AUD", 2),
            (Cad::CODE, Cad::MINOR_EXPONENT, "CAD", 2),
            (Chf::CODE, Chf::MINOR_EXPONENT, "CHF", 2),
            (Btc::CODE, Btc::MINOR_EXPONENT, "BTC", 8),
            (Eth::CODE, Eth::MINOR_EXPONENT, "ETH", 18),
            (Usdt::CODE, Usdt::MINOR_EXPONENT, "USDT", 6),
            (Usdc::CODE, Usdc::MINOR_EXPONENT, "USDC", 6),
        ];
        for (code, exponent, text, expected) in defined {
            assert_eq!(code.as_str(), text);
            assert_eq!(exponent, expected, "{text}");
        }
    }
}
