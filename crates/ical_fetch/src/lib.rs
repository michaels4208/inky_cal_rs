//! Fetches events from an iCal URL, expands recurring ones, localizes their
//! times, and returns those that fall within a requested range of days.

mod component;
mod event;
mod fetch;
mod time;
mod timezone;

use std::{error, fmt, ops::RangeInclusive};

use jiff::{civil::Date, tz::TimeZone};

pub use event::{Event, When};
pub use fetch::fetch;

/// Downloads a calendar and returns its events. See [`fetch()`] and [`parse`].
pub fn fetch_events(
    url: &str,
    days: RangeInclusive<Date>,
    time_zone: &TimeZone,
) -> Result<Vec<Event>, Error> {
    parse(&fetch(url)?, days, time_zone)
}

/// Returns the events in iCal data that touch any of `days`, in no particular
/// order, with times converted to `time_zone`.
///
/// Cancelled events are left out, as are any with a missing or invalid start.
pub fn parse(
    ical: &[u8],
    days: RangeInclusive<Date>,
    time_zone: &TimeZone,
) -> Result<Vec<Event>, Error> {
    let calendars = component::parse(ical);
    if calendars.is_empty() {
        return Err(Error::NotACalendar);
    }
    Ok(calendars
        .iter()
        .flat_map(|calendar| event::expand(calendar, &days, time_zone))
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Download(http_get::Error),
    /// The data was not iCal, e.g. a sign-in page.
    NotACalendar,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Download(error) => error.fmt(f),
            Error::NotACalendar => write!(f, "the link did not return an iCal calendar"),
        }
    }
}

impl error::Error for Error {}
