//! Currency codes, and currencies known at compile time.

use core::fmt;
use core::str::FromStr;

use crate::ParseMoneyRejection;

#[cfg(creusot)]
use creusot_std::macros::trusted;

/// The shortest valid code.
const MIN_LEN: usize = 3;
/// The longest valid code.
const MAX_LEN: usize = 8;

/// A currency code: 3 to 8 characters, each an ASCII uppercase letter or a
/// digit. There is no table of known currencies; any well-formed code is
/// accepted.
///
/// Stored inline, so the type is `Copy` and allocation-free. The unused tail of
/// `bytes` is always zero, so the derived order is the order of the codes.
// Under Creusot, `PartialEq` comes from Creusot's derive, proved against the
// deep model. A normal build uses the standard derives; `Ord` and `Hash` are
// not used by any proof, so they exist only in a normal build.
#[derive(Clone, Copy, Eq)]
#[cfg_attr(not(creusot), derive(PartialEq, PartialOrd, Ord, Hash))]
#[cfg_attr(
    creusot,
    derive(creusot_std::std::cmp::PartialEq, creusot_std::model::DeepModel)
)]
pub struct CurrencyCode {
    bytes: [u8; MAX_LEN],
    len: u8,
}

/// Reads a code from bytes. Trusted for Creusot with no contract: a loop
/// invariant cannot be written in a `const fn`.
#[cfg_attr(creusot, trusted)]
const fn parse_code(input: &[u8]) -> Option<CurrencyCode> {
    let len = input.len();
    if len < MIN_LEN || len > MAX_LEN {
        return None;
    }
    let mut bytes = [0u8; MAX_LEN];
    let mut i = 0;
    // `i < len <= MAX_LEN`, so neither index is out of bounds.
    while i < len {
        let b = input[i];
        if !(b.is_ascii_uppercase() || b.is_ascii_digit()) {
            return None;
        }
        bytes[i] = b;
        i += 1;
    }
    Some(CurrencyCode {
        bytes,
        len: len as u8,
    })
}

impl CurrencyCode {
    /// US dollar.
    pub const USD: Self = Self::from_static("USD");
    /// Bitcoin.
    pub const BTC: Self = Self::from_static("BTC");

    /// A code from a literal, for use in a `const` context, where an invalid
    /// literal is a compile error:
    ///
    /// ```
    /// use cala_money::CurrencyCode;
    /// const SATS: CurrencyCode = CurrencyCode::from_static("SATS");
    /// assert_eq!(SATS.code(), "SATS");
    /// ```
    ///
    /// ```compile_fail
    /// use cala_money::CurrencyCode;
    /// const BAD: CurrencyCode = CurrencyCode::from_static("usd");
    /// ```
    ///
    /// Outside a `const` context an invalid literal panics; parse runtime
    /// input with [`FromStr`] instead.
    #[cfg_attr(creusot, trusted)]
    pub const fn from_static(code: &'static str) -> Self {
        match parse_code(code.as_bytes()) {
            Some(c) => c,
            None => panic!("invalid currency code literal"),
        }
    }

    /// The code as text, e.g. `"USD"`.
    #[cfg_attr(creusot, trusted)]
    pub fn code(&self) -> &str {
        match self.bytes.get(..self.len as usize) {
            // Only ASCII bytes are ever stored, so this is always valid UTF-8.
            Some(bytes) => core::str::from_utf8(bytes).unwrap_or_default(),
            None => "",
        }
    }
}

impl FromStr for CurrencyCode {
    type Err = ParseMoneyRejection;

    #[cfg_attr(creusot, trusted)]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match parse_code(s.as_bytes()) {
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
        f.write_str(self.code())
    }
}

impl fmt::Debug for CurrencyCode {
    #[cfg_attr(creusot, trusted)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CurrencyCode({})", self.code())
    }
}

/// A currency known at compile time. Define one with [`define_currency!`].
pub trait StaticCurrency: Copy + 'static {
    /// The currency code.
    const CODE: CurrencyCode;
    /// The number of decimal places of the minor unit: 2 for USD, 8 for BTC.
    const MINOR_EXPONENT: u8;
}

/// Defines a zero-sized currency marker type implementing [`StaticCurrency`].
///
/// ```
/// cala_money::define_currency!(Sat, "SAT", minor: 0);
/// use cala_money::StaticCurrency;
/// assert_eq!(Sat::CODE.code(), "SAT");
/// ```
///
/// An amount may carry up to 12 digits below the minor unit, and 38 decimal
/// places is the most a `u128` can hold, so a minor exponent above 26 does not
/// compile:
///
/// ```compile_fail
/// cala_money::define_currency!(Tiny, "TINY", minor: 27);
/// ```
///
/// An invalid code does not compile either:
///
/// ```compile_fail
/// cala_money::define_currency!(Bad, "bad", minor: 2);
/// ```
#[macro_export]
macro_rules! define_currency {
    ($name:ident, $code:literal, minor: $minor:literal) => {
        #[doc = concat!("The currency `", $code, "`.")]
        #[derive(Clone, Copy, Debug)]
        pub struct $name;

        const _: () = assert!(
            $minor + 12 <= 38,
            "a currency's minor exponent plus 12 must be at most 38"
        );
        const _: $crate::CurrencyCode = $crate::CurrencyCode::from_static($code);

        impl $crate::StaticCurrency for $name {
            const CODE: $crate::CurrencyCode = $crate::CurrencyCode::from_static($code);
            const MINOR_EXPONENT: u8 = $minor;
        }
    };
}

/// The currencies lana uses.
pub mod currencies {
    crate::define_currency!(Usd, "USD", minor: 2);
    crate::define_currency!(Eur, "EUR", minor: 2);
    crate::define_currency!(Gbp, "GBP", minor: 2);
    crate::define_currency!(Btc, "BTC", minor: 8);
    crate::define_currency!(Usdc, "USDC", minor: 6);
}

#[cfg(test)]
mod tests {
    use super::currencies::*;
    use super::*;

    #[test]
    fn parses_well_formed_codes() {
        for code in ["USD", "BTC", "USDC", "XAU", "ABCDEFGH", "A1B", "123"] {
            let parsed: CurrencyCode = code.parse().unwrap();
            assert_eq!(parsed.code(), code);
            assert_eq!(parsed.to_string(), code);
        }
        assert_eq!(CurrencyCode::try_from("SATS").unwrap().code(), "SATS");
        assert_eq!(
            CurrencyCode::try_from(String::from("EUR")).unwrap().code(),
            "EUR"
        );
    }

    #[test]
    fn rejects_malformed_codes() {
        for code in [
            "",
            "US",
            "usd",
            "Usd",
            "ABCDEFGHI",
            "US D",
            "US-D",
            "ÜSD",
            " USD",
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
        assert_eq!(CurrencyCode::BTC.code(), "BTC");
        assert_ne!(CurrencyCode::USD, CurrencyCode::BTC);
        let usdc: CurrencyCode = "USDC".parse().unwrap();
        assert_ne!(CurrencyCode::USD, usdc);
        assert!(CurrencyCode::BTC < CurrencyCode::USD);
        assert!(CurrencyCode::USD < usdc);
        assert_eq!(format!("{:?}", CurrencyCode::USD), "CurrencyCode(USD)");
    }

    #[test]
    fn static_currencies() {
        assert_eq!(Usd::CODE, CurrencyCode::USD);
        assert_eq!(Usd::MINOR_EXPONENT, 2);
        assert_eq!(Eur::CODE.code(), "EUR");
        assert_eq!(Gbp::MINOR_EXPONENT, 2);
        assert_eq!(Btc::CODE, CurrencyCode::BTC);
        assert_eq!(Btc::MINOR_EXPONENT, 8);
        assert_eq!(Usdc::CODE.code(), "USDC");
        assert_eq!(Usdc::MINOR_EXPONENT, 6);
    }
}
