//! Currency codes, currencies known at compile time, and the [`Currency`]
//! trait over both.

use core::fmt;
use core::str::FromStr;

use crate::{MoneyRejection, ParseMoneyRejection};

pub use crate::currency_table::CurrencyCode;

#[cfg(creusot)]
use creusot_std::{
    macros::{ensures, logic, trusted},
    model::DeepModel,
};

/// Generates [`CurrencyCode`] from the rows in `currency_table.rs`: one
/// variant per row, with its code and minor exponent.
macro_rules! currency_codes {
    ($($variant:ident, $code:literal, $exponent:literal;)+) => {
        /// A currency code: one of the ISO 4217 and crypto codes `rusty-money`
        /// 0.5.1 knows, which is what cala accepted before `cala-money`.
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

            /// The number of decimal places of the minor unit: 2 for USD,
            /// 8 for BTC.
            pub const fn minor_exponent(self) -> u8 {
                match self {
                    $(CurrencyCode::$variant => $exponent,)+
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

/// A currency known at compile time. Define one with [`define_currency!`].
pub trait StaticCurrency: Copy + 'static {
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
pub trait Currency: Copy + 'static {
    /// The code this currency stands for.
    #[cfg(creusot)]
    #[logic]
    fn code_log(self) -> CurrencyCode;

    /// The code this currency stands for.
    #[cfg_attr(creusot, ensures(result.deep_model() == self.code_log().deep_model()))]
    fn currency_code(self) -> CurrencyCode;

    /// The currency for `code`. `CurrencyMismatch` when this type cannot stand
    /// for `code`: never for [`AnyCurrency`], and for a static currency exactly
    /// when `code` is not its own.
    #[cfg_attr(creusot, ensures(match result {
        Ok(currency) => currency.code_log().deep_model() == code.deep_model(),
        Err(MoneyRejection::CurrencyMismatch) => true,
        Err(_) => false,
    }))]
    fn from_code(code: CurrencyCode) -> Result<Self, MoneyRejection>;
}

/// A currency carried at run time: the code itself.
pub type AnyCurrency = CurrencyCode;

impl Currency for CurrencyCode {
    #[cfg(creusot)]
    #[logic(open)]
    fn code_log(self) -> CurrencyCode {
        self
    }

    #[cfg_attr(creusot, ensures(result == self))]
    fn currency_code(self) -> CurrencyCode {
        self
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(currency) => currency == code,
        Err(_) => false,
    }))]
    fn from_code(code: CurrencyCode) -> Result<Self, MoneyRejection> {
        Ok(code)
    }
}

impl<C: StaticCurrency> Currency for C {
    #[cfg(creusot)]
    #[logic(open)]
    fn code_log(self) -> CurrencyCode {
        C::CODE
    }

    #[cfg_attr(creusot, ensures(result.deep_model() == C::CODE.deep_model()))]
    fn currency_code(self) -> CurrencyCode {
        C::CODE
    }

    #[cfg_attr(creusot, ensures(match result {
        Ok(_) => code.deep_model() == C::CODE.deep_model(),
        Err(MoneyRejection::CurrencyMismatch) => code.deep_model() != C::CODE.deep_model(),
        Err(_) => false,
    }))]
    fn from_code(code: CurrencyCode) -> Result<Self, MoneyRejection> {
        if code != C::CODE {
            return Err(MoneyRejection::CurrencyMismatch);
        }
        Ok(C::INSTANCE)
    }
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
        #[doc = concat!("The currency `", stringify!($code), "`.")]
        #[derive(Clone, Copy, Debug)]
        pub struct $name;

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

    /// Temporary: the table is a faithful copy of `rusty-money` 0.5.1. Every
    /// code is found there (in `iso` first, as cala looked it up) with the
    /// same exponent; the row count equals the two lists' lengths, counted
    /// from its source (189 + 14). Removed with the `rusty-money`
    /// dev-dependency.
    #[test]
    fn table_matches_rusty_money() {
        for &code in CurrencyCode::ALL {
            let exponent = match rusty_money::iso::find(code.as_str()) {
                Some(currency) => currency.exponent,
                None => {
                    rusty_money::crypto::find(code.as_str())
                        .unwrap_or_else(|| panic!("{code} is not in rusty-money"))
                        .exponent
                }
            };
            assert_eq!(exponent, u32::from(code.minor_exponent()), "{code}");
        }
    }
}
