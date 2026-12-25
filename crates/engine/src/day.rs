//! Dates of the law. Some are in the 16th century, some in 2222, which LEGI uses for "not yet known".

use crate::coder::Bits;

/// Year, month and day packed so that days sort and fit in 18 bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day(u32);

const FIRST_YEAR: u32 = 1530;

impl Day {
    /// From "2026-12-24". Dates before 1530 are read as 1530.
    pub fn parse(iso: &str) -> Option<Day> {
        let mut parts = iso.split('-').map(|p| p.parse::<u32>().ok());
        let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
        let valid = (1..=12).contains(&month) && (1..=31).contains(&day);
        let packed = (year.max(FIRST_YEAR) - FIRST_YEAR) * 372 + (month.max(1) - 1) * 31 + day.max(1) - 1;
        (valid && packed < 1 << 18).then_some(Day(packed))
    }

    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", FIRST_YEAR + self.0 / 372, self.0 / 31 % 12 + 1, self.0 % 31 + 1)
    }

    pub fn code(self, bits: &mut impl Bits) -> Day {
        Day(bits.raw(self.0, 18))
    }
}

#[cfg(test)]
mod tests {
    use super::Day;

    #[test]
    fn goes_both_ways() {
        for iso in ["1539-08-25", "1804-03-21", "2026-12-24", "2222-02-22", "2000-01-31"] {
            assert_eq!(Day::parse(iso).unwrap().iso(), iso);
        }
        assert!(Day::parse("1804-03-21") < Day::parse("1804-04-01"));
        assert_eq!(Day::parse("2026-13-01"), None);
    }
}
