//! Calendar days, without times and time zones.

use std::fmt;
use std::str::FromStr;

use anyhow::{Context, Error, Result, ensure};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

/// Days since 1 January 1970. Written as `2026-01-31` in files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(i32);

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        let valid = (1..=9999).contains(&year) && (1..=12).contains(&month);
        (valid && day >= 1 && day <= days_in(year, month)).then(|| {
            // Howard Hinnant's algorithm: years begin in March, so that the
            // leap day comes last.
            let year = if month <= 2 { year - 1 } else { year };
            let era = year.div_euclid(400);
            let of_era = year.rem_euclid(400);
            let of_year = (153 * ((month as i32 + 9) % 12) + 2) / 5 + day as i32 - 1;
            let days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
            Date(era * 146_097 + days - 719_468)
        })
    }

    pub fn from_unix_seconds(seconds: i64) -> Option<Date> {
        let days = i32::try_from(seconds.div_euclid(86_400)).ok()?;
        // The years 1 to 9999.
        (-719_162..=2_932_896).contains(&days).then_some(Date(days))
    }

    /// Year, month and day.
    pub fn parts(self) -> (i32, u32, u32) {
        let days = self.0 + 719_468;
        let era = days.div_euclid(146_097);
        let of_era = days.rem_euclid(146_097);
        let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let month = (5 * of_year + 2) / 153;
        let day = of_year - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        let year = year + era * 400 + i32::from(month <= 2);
        (year, month as u32, day as u32)
    }

    pub fn plus(self, days: i32) -> Date {
        Date(self.0.saturating_add(days).clamp(-719_162, 2_932_896))
    }

    /// Days from `other` to this date.
    pub fn since(self, other: Date) -> i32 {
        self.0 - other.0
    }

    /// 0 is Monday.
    pub fn weekday(self) -> u32 {
        (self.0 + 3).rem_euclid(7) as u32
    }

    /// Such as `31 Jan`.
    pub fn short(self) -> String {
        let (_, month, day) = self.parts();
        format!("{day} {}", MONTHS[month as usize - 1])
    }
}

fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// How the dates of a task are shown on its topic.
pub fn range_text(start: Option<Date>, due: Option<Date>) -> Option<String> {
    match (start, due) {
        (Some(start), Some(due)) if start == due => Some(due.short()),
        (Some(start), Some(due)) => Some(format!("{} – {}", start.short(), due.short())),
        (Some(start), None) => Some(format!("from {}", start.short())),
        (None, Some(due)) => Some(format!("due {}", due.short())),
        (None, None) => None,
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (year, month, day) = self.parts();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

impl FromStr for Date {
    type Err = Error;

    /// Reads `2026-01-31`; a time after it is ignored.
    fn from_str(text: &str) -> Result<Date> {
        let problem = || format!("\"{text}\" is not a date such as 2026-01-31");
        let trimmed = text.trim();
        let day = trimmed.split(['T', ' ']).next().unwrap_or_default();
        let parts: Vec<&str> = day.split('-').collect();
        ensure!(parts.len() == 3, problem());
        let number = |index: usize| parts[index].parse::<u32>().with_context(problem);
        let year = i32::try_from(number(0)?).with_context(problem)?;
        Date::new(year, number(1)?, number(2)?).with_context(problem)
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_calendar_dates_agree() {
        let first = Date::new(1599, 12, 31).unwrap();
        let mut previous = first;
        for step in 1..200_000 {
            let date = first.plus(step);
            let (year, month, day) = date.parts();
            assert_eq!(Date::new(year, month, day), Some(date));
            assert!(date > previous);
            previous = date;
        }
        assert_eq!(Date::new(1970, 1, 1).unwrap().since(Date(0)), 0);
        // A Thursday.
        assert_eq!(Date(0).weekday(), 3);
        assert_eq!(Date::new(2023, 2, 29), None);
        assert!(Date::new(2024, 2, 29).is_some());
    }

    #[test]
    fn reads_and_writes_iso_dates() {
        let date: Date = "2026-03-09T08:00:00.000Z".parse().unwrap();
        assert_eq!(date.to_string(), "2026-03-09");
        for bad in ["", "2026", "2026-13-01", "2026-02-30", "a-b-c", "-1-2-3"] {
            assert!(bad.parse::<Date>().is_err(), "{bad}");
        }
        assert_eq!(Date::from_unix_seconds(i64::MAX), None);
    }
}
