//! Parses iCal dates and times.

use jiff::{
    civil::{Date, DateTime},
    tz::TimeZone,
};

use crate::{component::Property, timezone::TimeZones};

/// A `DATE` or `DATE-TIME` value.
#[derive(Clone, Debug)]
pub enum TimeValue {
    Date(Date),
    DateTime(DateTime, TimeZone),
}

impl TimeValue {
    /// Parses a property holding one value.
    pub fn parse(property: &Property, zones: &TimeZones) -> Option<Self> {
        Self::parse_list(property, zones).next()
    }

    /// Parses a property holding comma-separated values. For periods, returns
    /// their starts.
    pub fn parse_list<'a>(
        property: &'a Property,
        zones: &'a TimeZones,
    ) -> impl Iterator<Item = Self> + 'a {
        property.value.split(',').filter_map(|value| {
            let value = value.split('/').next()?.trim();
            if let Some(date) = parse_date(value) {
                return Some(TimeValue::Date(date));
            }
            let (datetime, utc) = parse_datetime(value)?;
            let zone = match property.param("TZID") {
                _ if utc => TimeZone::UTC,
                Some(id) => zones.get(id),
                None => zones.local().clone(),
            };
            Some(TimeValue::DateTime(datetime, zone))
        })
    }

    /// The clock time in `zone`. Dates have none, so they become midnight.
    pub fn wall_time(&self, zone: &TimeZone) -> DateTime {
        match self {
            TimeValue::Date(date) => date.at(0, 0, 0, 0),
            TimeValue::DateTime(datetime, own) => convert(*datetime, own, zone),
        }
    }
}

/// Converts a clock time between zones.
pub fn convert(datetime: DateTime, from: &TimeZone, to: &TimeZone) -> DateTime {
    from.to_zoned_datetime(datetime).map_or(datetime, |zoned| {
        zoned.with_time_zone(to.clone()).datetime()
    })
}

pub fn parse_date(value: &str) -> Option<Date> {
    if value.len() != 8 {
        return None;
    }
    Date::strptime("%Y%m%d", value).ok()
}

/// Parses `20261222T093000`, returning whether it had the UTC suffix `Z`.
pub fn parse_datetime(value: &str) -> Option<(DateTime, bool)> {
    let (value, utc) = match value.strip_suffix('Z') {
        Some(value) => (value, true),
        None => (value, false),
    };
    Some((DateTime::strptime("%Y%m%dT%H%M%S", value).ok()?, utc))
}
