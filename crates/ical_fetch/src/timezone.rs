//! Resolves the time zone names used in a calendar.

use std::collections::HashMap;

use jiff::tz::TimeZone;

use crate::{component::Component, time};

/// The time zones of one calendar, by `TZID`.
pub struct TimeZones {
    zones: HashMap<String, TimeZone>,
    local: TimeZone,
}

impl TimeZones {
    pub fn new(calendar: &Component, local: &TimeZone) -> Self {
        let zones = calendar
            .children_named("VTIMEZONE")
            .filter_map(|definition| {
                let id = definition.value("TZID")?;
                let zone = by_name(id).or_else(|| from_definition(definition))?;
                Some((id.to_owned(), zone))
            })
            .collect();
        Self {
            zones,
            local: local.clone(),
        }
    }

    pub fn local(&self) -> &TimeZone {
        &self.local
    }

    /// Unknown zones are treated as local time.
    pub fn get(&self, id: &str) -> TimeZone {
        self.zones
            .get(id)
            .cloned()
            .or_else(|| by_name(id))
            .unwrap_or_else(|| self.local.clone())
    }
}

/// Looks up an IANA name, including after a vendor prefix such as
/// `/citadel.org/20210210_1/Europe/Berlin`.
fn by_name(id: &str) -> Option<TimeZone> {
    let id = id.trim();
    std::iter::once(id)
        .chain(id.match_indices('/').map(|(i, _)| &id[i + 1..]))
        .filter(|name| !name.is_empty())
        .find_map(|name| TimeZone::get(name).ok())
}

/// Builds a zone from the calendar's own rules, for names that are not IANA ones
/// (Outlook uses e.g. `Eastern Standard Time`). Uses only the latest rules.
fn from_definition(definition: &Component) -> Option<TimeZone> {
    let latest = |name| {
        definition
            .children_named(name)
            .max_by_key(|rules| rules.value("DTSTART").unwrap_or_default().to_owned())
    };
    let (standard, daylight) = (latest("STANDARD"), latest("DAYLIGHT"));
    let offset = |rules: &Component| posix_offset(rules.value("TZOFFSETTO")?);

    let only = match (standard, daylight) {
        (Some(standard), Some(daylight)) => {
            if let (Some(to_standard), Some(to_daylight)) =
                (posix_transition(standard), posix_transition(daylight))
            {
                let (standard, daylight) = (offset(standard)?, offset(daylight)?);
                let rules = format!("<STD>{standard}<DST>{daylight},{to_daylight},{to_standard}");
                return TimeZone::posix(&rules).ok();
            }
            standard
        }
        (standard, daylight) => standard.or(daylight)?,
    };
    TimeZone::posix(&format!("<STD>{}", offset(only)?)).ok()
}

/// Converts `-0500` to `+05:00`; POSIX offsets have the opposite sign.
fn posix_offset(offset: &str) -> Option<String> {
    let offset = offset.trim();
    let (sign, digits) = match offset.split_at_checked(1)? {
        ("-", digits) => ('+', digits),
        ("+", digits) => ('-', digits),
        _ => return None,
    };
    Some(format!("{sign}{}:{}", digits.get(..2)?, digits.get(2..4)?))
}

/// Converts a yearly rule such as `BYMONTH=3;BYDAY=2SU` to `M3.2.0/02:00:00`.
fn posix_transition(rules: &Component) -> Option<String> {
    let rule = rules.value("RRULE")?.to_ascii_uppercase();
    let part = |name| {
        rule.split(';')
            .filter_map(|part| part.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
    };
    let month: u8 = part("BYMONTH")?.parse().ok()?;
    let by_day = part("BYDAY")?;
    let (week, day) = by_day.split_at_checked(by_day.len().checked_sub(2)?)?;
    let week = match week.trim_start_matches('+') {
        "-1" => 5, // POSIX for "last"
        week => week.parse::<u8>().ok()?,
    };
    let day = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"]
        .iter()
        .position(|name| *name == day)?;
    let time = time::parse_datetime(rules.value("DTSTART")?)?.0.time();
    Some(format!(
        "M{month}.{week}.{day}/{}",
        time.strftime("%H:%M:%S")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component;
    use jiff::civil::date;

    #[test]
    fn strips_vendor_prefixes() {
        let zone = by_name("/citadel.org/20210210_1/Europe/Berlin").unwrap();
        assert_eq!(zone.iana_name(), Some("Europe/Berlin"));
        assert!(by_name("Eastern Standard Time").is_none());
    }

    #[test]
    fn uses_the_calendars_own_rules() {
        let calendar = &component::parse(
            b"BEGIN:VCALENDAR\nBEGIN:VTIMEZONE\nTZID:Eastern Standard Time\n\
            BEGIN:STANDARD\nDTSTART:16010101T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\n\
            RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=1SU;BYMONTH=11\nEND:STANDARD\n\
            BEGIN:DAYLIGHT\nDTSTART:16010101T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\n\
            RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=2SU;BYMONTH=3\nEND:DAYLIGHT\n\
            END:VTIMEZONE\nEND:VCALENDAR\n",
        )[0];
        let zones = TimeZones::new(calendar, &TimeZone::UTC);
        let ours = zones.get("Eastern Standard Time");
        let real = TimeZone::get("America/New_York").unwrap();
        let mut hour = date(2026, 1, 1).at(0, 30, 0, 0);
        while hour.year() == 2026 {
            let timestamp = |zone: &TimeZone| zone.to_zoned_datetime(hour).unwrap().timestamp();
            assert_eq!(timestamp(&ours), timestamp(&real), "{hour}");
            hour = hour.saturating_add(jiff::ToSpan::hours(1));
        }
    }

    #[test]
    fn unknown_zones_are_local() {
        let local = TimeZone::get("Asia/Tokyo").unwrap();
        let zones = TimeZones::new(&Component::default(), &local);
        assert_eq!(zones.get("Nowhere/Special"), local);
    }
}
