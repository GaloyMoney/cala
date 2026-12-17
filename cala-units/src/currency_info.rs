//! `CurrencyInfo`: a currency standing alone as a value, with what a reader
//! of the stored form needs to know about it.
//!
//! [`AnyCurrency`](crate::AnyCurrency) is [`CurrencyCode`] and is written as
//! the bare code wherever it appears: the `currency` of an amount, `quote` /
//! `base` of a rate, a map key. A field that holds a currency on its own and
//! is read by systems without the currency table (an event field, a stored
//! record) uses `CurrencyInfo` instead, written as
//! `{"code": "USD", "minor_units_per_major": 100, "is_iso": true}`.
//!
//! It is not a [`Unit`](crate::Unit): amounts are not counted in it.

use crate::CurrencyCode;

/// A currency standing alone as a value: its code, with the minor units in
/// one major unit and whether the code is on the ISO 4217 list. Both are
/// read from the currency table, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CurrencyInfo {
    code: CurrencyCode,
}

impl CurrencyInfo {
    /// The code.
    pub const fn code(self) -> CurrencyCode {
        self.code
    }

    /// How many minor units make one major unit: 100 for USD, 100 000 000
    /// for BTC.
    pub fn minor_units_per_major(self) -> u128 {
        self.code.minor_units_per_major()
    }

    /// Whether the code is on the ISO 4217 list (which also holds metals,
    /// fund units and test codes, so it is not the same as "fiat").
    pub const fn is_iso(self) -> bool {
        self.code.is_iso4217()
    }

    /// The symbol written with an amount: `$`, `€`, `₿`, or the code itself
    /// where the currency has none.
    pub fn symbol(self) -> &'static str {
        crate::format_table::style(self.code).1
    }

    /// Whether the symbol is written before the amount (`$1.00`) or after it
    /// (`1.00 USDC`).
    pub fn symbol_first(self) -> bool {
        crate::format_table::style(self.code).2
    }
}

impl From<CurrencyCode> for CurrencyInfo {
    fn from(code: CurrencyCode) -> Self {
        Self { code }
    }
}

impl From<CurrencyInfo> for CurrencyCode {
    fn from(info: CurrencyInfo) -> Self {
        info.code
    }
}

impl core::fmt::Display for CurrencyInfo {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.code, f)
    }
}
