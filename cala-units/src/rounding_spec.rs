//! `RoundingSpec`: a scale and a rounding, as one serialisable value.
//!
//! A number does not carry a rounding mode; the crossing that rounds names it.
//! When the scale and the mode come from configuration, they travel together
//! as one spec, passed to [`Rational::round`](crate::Rational::round). There is no
//! default.

use crate::{AnyScale, Scale, ScaleOutOfRange, raw::Rounding};

#[cfg(creusot)]
use creusot_std::{logic::Int, macros::*};

/// Round to `scale` digits after the point with `rounding`.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, Hash))]
pub struct RoundingSpec {
    scale: AnyScale,
    rounding: Rounding,
}

#[cfg(creusot)]
impl RoundingSpec {
    /// The scale.
    #[logic]
    pub fn scale_marker_log(self) -> AnyScale {
        self.scale
    }

    /// The scale, as a mathematical integer.
    #[logic(open)]
    pub fn scale_log(self) -> Int {
        self.scale_marker_log().scale_log()
    }

    /// The rounding.
    #[logic]
    pub fn rounding_log(self) -> Rounding {
        self.rounding
    }
}

impl RoundingSpec {
    /// Round to `scale` digits with `rounding`. `ScaleOutOfRange` exactly when
    /// `scale` is outside `-38..=38`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(spec) => spec.scale_log() == scale@ && spec.rounding_log() == rounding,
        Err(_) => scale@ < -38 || scale@ > 38,
    }))]
    pub fn try_new(scale: i8, rounding: Rounding) -> Result<Self, ScaleOutOfRange> {
        match AnyScale::try_new(scale) {
            Ok(scale) => Ok(Self { scale, rounding }),
            Err(e) => Err(e),
        }
    }

    /// Round to `scale` with `rounding`.
    #[cfg_attr(creusot, ensures(result.scale_marker_log() == scale && result.rounding_log() == rounding))]
    pub fn new(scale: AnyScale, rounding: Rounding) -> Self {
        Self { scale, rounding }
    }

    /// The scale.
    #[cfg_attr(creusot, ensures(result@ == self.scale_log()))]
    pub fn scale(self) -> i8 {
        self.scale.scale()
    }

    /// The scale, as the marker a crossing takes.
    #[cfg_attr(creusot, ensures(result == self.scale_marker_log()))]
    pub fn scale_marker(self) -> AnyScale {
        self.scale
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
        assert_eq!(spec.scale(), 6);
        assert!(matches!(spec.rounding(), Rounding::AwayFromZero));
        assert!(RoundingSpec::try_new(38, Rounding::TowardZero).is_ok());
        assert!(RoundingSpec::try_new(-38, Rounding::TowardZero).is_ok());
        assert!(RoundingSpec::try_new(39, Rounding::TowardZero).is_err());
        assert!(RoundingSpec::try_new(-39, Rounding::TowardZero).is_err());
    }
}
