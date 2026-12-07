//! `RoundingSpec`: the precision and rounding of a calculation, as one value.
//!
//! An amount does not carry a rounding mode. The calculation does: it holds
//! one spec, usually read from configuration, and passes it to each operation
//! that rounds. There is no default.

use crate::{PrecisionTooFine, raw, raw::Rounding};

#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*};

/// Round to `exponent` decimal places with `rounding`. `exponent` is at most
/// 38.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
pub struct RoundingSpec {
    exponent: u8,
    rounding: Rounding,
}

#[cfg(creusot)]
impl Invariant for RoundingSpec {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! { self.exponent_log() <= 38 }
    }
}

#[cfg(creusot)]
impl RoundingSpec {
    /// The number of decimal places, as a mathematical integer.
    #[logic]
    #[ensures(0 <= result && result <= 255)]
    pub fn exponent_log(self) -> Int {
        pearlite! { self.exponent@ }
    }

    /// The rounding.
    #[logic]
    pub fn rounding_log(self) -> Rounding {
        self.rounding
    }
}

impl RoundingSpec {
    /// Round to `exponent` decimal places with `rounding`. `PrecisionTooFine`
    /// exactly when `exponent > 38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(spec) => spec.exponent_log() == exponent@ && spec.rounding_log() == rounding,
        Err(_) => exponent@ > 38,
    }))]
    pub fn try_new(exponent: u8, rounding: Rounding) -> Result<Self, PrecisionTooFine> {
        if exponent > raw::MAX_DIGITS {
            Err(PrecisionTooFine)
        } else {
            Ok(Self { exponent, rounding })
        }
    }

    /// The number of decimal places. At most 38.
    #[cfg_attr(creusot, ensures(result@ == self.exponent_log() && result@ <= 38))]
    pub fn exponent(self) -> u8 {
        self.exponent
    }

    /// The rounding.
    #[cfg_attr(creusot, ensures(result == self.rounding_log()))]
    pub fn rounding(self) -> Rounding {
        self.rounding
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spec_holds_its_parts() {
        let spec = RoundingSpec::try_new(6, Rounding::AwayFromZero).unwrap();
        assert_eq!(spec.exponent(), 6);
        assert!(matches!(spec.rounding(), Rounding::AwayFromZero));
        assert!(RoundingSpec::try_new(38, Rounding::TowardZero).is_ok());
        assert!(RoundingSpec::try_new(39, Rounding::TowardZero).is_err());
    }
}
