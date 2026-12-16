//! Calendar days, for interest that follows the calendar year.
//!
//! A [`Day`] is a year of the Gregorian calendar and a day of that year. The
//! length of a year (365 days, or 366 in a leap year) is worked out here from
//! the year, and nowhere else: no public function takes it from the caller, so
//! a leap year cannot be passed off as a common one, or a common one as a leap
//! year.
// As in `raw`: `match` is written out (no closures, no `?`) so the proofs can
// attach to each arm.
#![allow(clippy::manual_map, clippy::question_mark)]

use crate::InvalidDay;

#[cfg(creusot)]
use creusot_std::{invariant::Invariant, logic::Int, macros::*};

/// Whether `year` is a leap year of the Gregorian calendar, in logic:
/// divisible by 4 and not by 100, or divisible by 400.
#[cfg(creusot)]
#[logic(open)]
pub fn leap_year_log(year: Int) -> bool {
    pearlite! { (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 }
}

/// The days in the calendar year `year`, in logic: 365, or 366 in a leap
/// year.
#[cfg(creusot)]
#[logic(open)]
pub fn year_length_log(year: Int) -> Int {
    if leap_year_log(year) { 366 } else { 365 }
}

/// The days in month `month` (1 to 12) of `year`, in logic.
#[cfg(creusot)]
#[logic(open)]
pub fn month_length_log(year: Int, month: Int) -> Int {
    pearlite! {
        if month == 2 {
            if leap_year_log(year) { 29 } else { 28 }
        } else if month == 4 || month == 6 || month == 9 || month == 11 {
            30
        } else {
            31
        }
    }
}

/// The days of `year` before month `month` (1 to 12), in logic: the lengths
/// of the months before it, added up.
#[cfg(creusot)]
#[logic(open)]
#[variant(month)]
pub fn days_before_month_log(year: Int, month: Int) -> Int {
    pearlite! {
        if month <= 1 {
            0
        } else {
            days_before_month_log(year, month - 1) + month_length_log(year, month - 1)
        }
    }
}

/// The number of days in a calendar year.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub(crate) enum YearLength {
    /// 365 days.
    Common,
    /// 366 days.
    Leap,
}

/// The days in a year of length `year`, in logic.
#[cfg(creusot)]
#[logic(open(crate))]
pub(crate) fn year_length_days(year: YearLength) -> Int {
    match year {
        YearLength::Common => 365,
        YearLength::Leap => 366,
    }
}

impl YearLength {
    /// 365 or 366.
    #[cfg_attr(creusot, ensures(result@ == year_length_days(self)))]
    pub(crate) fn days(self) -> u32 {
        match self {
            YearLength::Common => 365,
            YearLength::Leap => 366,
        }
    }

    /// The length of the Gregorian calendar year `year`: `Leap` when `year` is
    /// divisible by 4 and not by 100, or divisible by 400.
    #[cfg_attr(creusot, ensures((result == YearLength::Leap) == leap_year_log(year@)))]
    #[cfg_attr(creusot, ensures(year_length_days(result) == year_length_log(year@)))]
    pub(crate) fn of_year(year: i64) -> Self {
        if year % 400 == 0 {
            YearLength::Leap
        } else if year % 100 == 0 {
            YearLength::Common
        } else if year % 4 == 0 {
            YearLength::Leap
        } else {
            YearLength::Common
        }
    }
}

/// A calendar day: a year of the Gregorian calendar and a day of that year,
/// counted from 1 for 1 January. Every value names a day that exists: the day
/// of the year is at most 365, or 366 in a leap year.
///
/// Interest takes the days it covers as a first `Day` and a number of days.
/// The length of each calendar year those days fall in follows from the
/// `Day`; the caller never states it.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq, PartialOrd, Ord, Hash))]
pub struct Day {
    year: i32,
    ordinal: u16,
}

#[cfg(creusot)]
impl Invariant for Day {
    #[logic(open)]
    fn invariant(self) -> bool {
        pearlite! {
            1 <= self.ordinal_log() && self.ordinal_log() <= year_length_log(self.year_log())
        }
    }
}

#[cfg(creusot)]
impl Day {
    /// The year, in logic.
    #[logic]
    pub fn year_log(self) -> Int {
        pearlite! { self.year@ }
    }

    /// The day of the year, from 1, in logic.
    #[logic]
    #[ensures(0 <= result && result <= u16::MAX@)]
    pub fn ordinal_log(self) -> Int {
        pearlite! { self.ordinal@ }
    }

    /// The days from this day to the end of its year, this day included, in
    /// logic.
    #[logic(open)]
    pub fn days_left_log(self) -> Int {
        year_length_log(self.year_log()) - self.ordinal_log() + 1
    }
}

impl Day {
    /// Day `ordinal` of `year`, counted from 1. `InvalidDay` exactly when
    /// `ordinal` is zero or above the days in `year`.
    #[cfg_attr(creusot, ensures(match result {
        Ok(d) => d.year_log() == year@ && d.ordinal_log() == ordinal@
            && 1 <= ordinal@ && ordinal@ <= year_length_log(year@),
        Err(_) => ordinal@ < 1 || ordinal@ > year_length_log(year@),
    }))]
    pub fn new(year: i32, ordinal: u16) -> Result<Self, InvalidDay> {
        let length = YearLength::of_year(i64::from(year)).days();
        if ordinal == 0 || u32::from(ordinal) > length {
            return Err(InvalidDay);
        }
        Ok(Self { year, ordinal })
    }

    /// Day `day` of month `month` of `year`, both counted from 1.
    /// `InvalidDay` exactly when there is no such day: 29 February of a year
    /// that is not a leap year, for one.
    #[cfg_attr(creusot, ensures(match result {
        Ok(d) => d.year_log() == year@
            && 1 <= month@ && month@ <= 12
            && 1 <= day@ && day@ <= month_length_log(year@, month@)
            && d.ordinal_log() == days_before_month_log(year@, month@) + day@,
        Err(_) => month@ < 1 || month@ > 12
            || day@ < 1 || day@ > month_length_log(year@, month@),
    }))]
    pub fn from_ymd(year: i32, month: u8, day: u8) -> Result<Self, InvalidDay> {
        let leap = match YearLength::of_year(i64::from(year)) {
            YearLength::Leap => true,
            YearLength::Common => false,
        };
        // The days before the month and the days in it, in a common year.
        let (before, length): (u16, u8) = match month {
            1 => (0, 31),
            2 => (31, 28),
            3 => (59, 31),
            4 => (90, 30),
            5 => (120, 31),
            6 => (151, 30),
            7 => (181, 31),
            8 => (212, 31),
            9 => (243, 30),
            10 => (273, 31),
            11 => (304, 30),
            12 => (334, 31),
            _ => return Err(InvalidDay),
        };
        let length = if leap && month == 2 { 29 } else { length };
        let shift: u16 = if leap && month > 2 { 1 } else { 0 };
        if day == 0 || day > length {
            return Err(InvalidDay);
        }
        // The table against the months added up, one month at a time.
        proof_assert!(days_before_month_log(year@, 1) == 0);
        proof_assert!(days_before_month_log(year@, 2) == 31);
        proof_assert!(month@ >= 3 ==> days_before_month_log(year@, 3) == 59 + shift@);
        proof_assert!(month@ >= 4 ==> days_before_month_log(year@, 4) == 90 + shift@);
        proof_assert!(month@ >= 5 ==> days_before_month_log(year@, 5) == 120 + shift@);
        proof_assert!(month@ >= 6 ==> days_before_month_log(year@, 6) == 151 + shift@);
        proof_assert!(month@ >= 7 ==> days_before_month_log(year@, 7) == 181 + shift@);
        proof_assert!(month@ >= 8 ==> days_before_month_log(year@, 8) == 212 + shift@);
        proof_assert!(month@ >= 9 ==> days_before_month_log(year@, 9) == 243 + shift@);
        proof_assert!(month@ >= 10 ==> days_before_month_log(year@, 10) == 273 + shift@);
        proof_assert!(month@ >= 11 ==> days_before_month_log(year@, 11) == 304 + shift@);
        proof_assert!(month@ >= 12 ==> days_before_month_log(year@, 12) == 334 + shift@);
        proof_assert!(days_before_month_log(year@, month@) == before@ + shift@);
        let start = match before.checked_add(shift) {
            Some(start) => start,
            // Proved unreachable: at most 335.
            None => {
                proof_assert!(false);
                return Err(InvalidDay);
            }
        };
        let ordinal = match start.checked_add(u16::from(day)) {
            Some(ordinal) => ordinal,
            // Proved unreachable: at most 366.
            None => {
                proof_assert!(false);
                return Err(InvalidDay);
            }
        };
        Ok(Self { year, ordinal })
    }

    /// The year.
    #[cfg_attr(creusot, ensures(result@ == self.year_log()))]
    pub fn year(self) -> i32 {
        self.year
    }

    /// The day of the year, from 1 for 1 January.
    #[cfg_attr(creusot, ensures(result@ == self.ordinal_log()))]
    pub fn ordinal(self) -> u16 {
        self.ordinal
    }

    /// The length of this day's year.
    #[cfg_attr(creusot, ensures(
        year_length_days(result) == year_length_log(self.year_log())
    ))]
    pub(crate) fn year_length(self) -> YearLength {
        YearLength::of_year(i64::from(self.year))
    }

    /// The length of the year after this day's year.
    #[cfg_attr(creusot, ensures(
        year_length_days(result) == year_length_log(self.year_log() + 1)
    ))]
    pub(crate) fn next_year_length(self) -> YearLength {
        match i64::from(self.year).checked_add(1) {
            Some(next) => YearLength::of_year(next),
            // Proved unreachable: a 32-bit year plus one fits in 64 bits.
            None => {
                proof_assert!(false);
                YearLength::Common
            }
        }
    }

    /// The days from this day to the end of its year, this day included: 1
    /// to 366.
    #[cfg_attr(creusot, ensures(
        result@ == self.days_left_log() && 1 <= result@ && result@ <= 366
    ))]
    #[allow(clippy::manual_unwrap_or_default)]
    pub(crate) fn days_left(self) -> u32 {
        let length = self.year_length().days();
        let after = match length.checked_sub(u32::from(self.ordinal)) {
            Some(after) => after,
            // Proved unreachable: the day of the year is within the year.
            None => {
                proof_assert!(false);
                0
            }
        };
        match after.checked_add(1) {
            Some(left) => left,
            // Proved unreachable: at most 366.
            None => {
                proof_assert!(false);
                1
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_year_length_follows_the_gregorian_rule() {
        for (year, leap) in [
            (1900, false),
            (2000, true),
            (2024, true),
            (2026, false),
            (2028, true),
            (2100, false),
            (-4, true),
            (0, true),
        ] {
            let expected = if leap {
                YearLength::Leap
            } else {
                YearLength::Common
            };
            assert_eq!(YearLength::of_year(year), expected);
        }
        assert_eq!(YearLength::Common.days(), 365);
        assert_eq!(YearLength::Leap.days(), 366);
    }

    #[test]
    fn the_days_left_in_a_year() {
        let left = |year, ordinal| Day::new(year, ordinal).unwrap().days_left();
        assert_eq!(left(2027, 1), 365);
        assert_eq!(left(2027, 365), 1);
        assert_eq!(left(2028, 1), 366);
        assert_eq!(left(2028, 366), 1);
        let new_years_eve = Day::new(2027, 365).unwrap();
        assert_eq!(new_years_eve.year_length(), YearLength::Common);
        assert_eq!(new_years_eve.next_year_length(), YearLength::Leap);
        assert_eq!(
            Day::new(i32::MAX, 1).unwrap().next_year_length(),
            YearLength::of_year(i64::from(i32::MAX) + 1)
        );
    }
}
