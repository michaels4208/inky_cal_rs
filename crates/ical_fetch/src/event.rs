//! Expands calendar events into the individual occurrences within a range.

use std::{
    collections::{HashMap, HashSet},
    ops::RangeInclusive,
};

use chrono::{Datelike, TimeZone as _, Timelike};
use jiff::{
    SignedDuration, Span, ToSpan,
    civil::{Date, DateTime, date},
    tz::TimeZone,
};
use rrule::{RRule, Tz, Unvalidated};

use crate::{
    component::Component,
    time::{self, TimeValue},
    timezone::TimeZones,
};

/// One occurrence of an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub title: String,
    pub when: When,
}

/// When an event takes place, in the requested time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Whole days, including `last`.
    AllDay {
        first: Date,
        last: Date,
    },
    Timed {
        start: DateTime,
        end: DateTime,
    },
}

impl When {
    fn touches(self, days: &RangeInclusive<Date>) -> bool {
        let (first, last) = match self {
            When::AllDay { first, last } => (first, last),
            // An event that ends at midnight does not touch the next day.
            When::Timed { start, end } if end > start => {
                (start.date(), end.saturating_sub(1.nanosecond()).date())
            }
            When::Timed { start, .. } => (start.date(), start.date()),
        };
        first <= *days.end() && last >= *days.start()
    }
}

/// How long an event lasts.
enum Length {
    Days(i64),
    Exact(SignedDuration),
    /// From a `DURATION`, whose days follow the calendar and not the clock.
    Span(Span),
}

pub fn expand(calendar: &Component, days: &RangeInclusive<Date>, local: &TimeZone) -> Vec<Event> {
    let zones = TimeZones::new(calendar, local);
    let events: Vec<&Component> = calendar.children_named("VEVENT").collect();

    // Edited occurrences of a recurring event are separate components with the
    // same UID, which say which original occurrence they replace.
    let mut replaced: HashMap<&str, Vec<TimeValue>> = HashMap::new();
    for event in &events {
        if let (Some(uid), Some(original)) = (event.value("UID"), event.property("RECURRENCE-ID")) {
            let originals = TimeValue::parse_list(original, &zones);
            replaced.entry(uid).or_default().extend(originals);
        }
    }

    events
        .iter()
        .filter(|event| {
            !event
                .value("STATUS")
                .is_some_and(|status| status.trim().eq_ignore_ascii_case("CANCELLED"))
        })
        .flat_map(|event| {
            let is_replacement = event.property("RECURRENCE-ID").is_some();
            let excluded = match event.value("UID") {
                Some(uid) if !is_replacement => replaced.get(uid).map(Vec::as_slice),
                _ => None,
            };
            occurrences(event, excluded.unwrap_or_default(), days, &zones).unwrap_or_default()
        })
        .collect()
}

fn occurrences(
    event: &Component,
    replaced: &[TimeValue],
    days: &RangeInclusive<Date>,
    zones: &TimeZones,
) -> Option<Vec<Event>> {
    let start = TimeValue::parse(event.property("DTSTART")?, zones)?;
    let length = length(event, &start, zones);
    // Recurrence follows the clock in the event's own zone, so that a 9:00
    // meeting stays at 9:00 there when daylight saving time changes.
    let (zone, all_day) = match &start {
        TimeValue::Date(_) => (TimeZone::UTC, true),
        TimeValue::DateTime(_, zone) => (zone.clone(), false),
    };
    let first = start.wall_time(&zone);

    let mut starts = vec![first];
    if event.property("RECURRENCE-ID").is_none() {
        // Look back far enough to find long events that are still under way, with
        // slack for time zone differences.
        let lookback = match &length {
            Length::Days(days) => days.days(),
            Length::Exact(duration) => (duration.as_hours() / 24 + 1).days(),
            Length::Span(span) => {
                let end = first.saturating_add(*span).date();
                (i64::from((end - first.date()).get_days()) + 1).days()
            }
        };
        let window =
            days.start()
                .saturating_sub(lookback)
                .saturating_sub(2.days())
                .at(0, 0, 0, 0)..=days.end().saturating_add(2.days()).at(23, 59, 59, 0);

        for rule in event.all("RRULE") {
            starts.extend(recur(&rule.value, first, &zone, all_day, &window).unwrap_or_default());
        }
        for extra in event.all("RDATE") {
            starts.extend(TimeValue::parse_list(extra, zones).map(|value| value.wall_time(&zone)));
        }

        let mut excluded_times = HashSet::new();
        let mut excluded_dates = HashSet::new();
        let exceptions = event
            .all("EXDATE")
            .flat_map(|property| TimeValue::parse_list(property, zones));
        for value in exceptions.chain(replaced.iter().cloned()) {
            match value {
                TimeValue::Date(date) => excluded_dates.insert(date),
                TimeValue::DateTime(..) if all_day => {
                    excluded_dates.insert(value.wall_time(&zone).date())
                }
                TimeValue::DateTime(..) => excluded_times.insert(value.wall_time(&zone)),
            };
        }
        starts.retain(|start| {
            !excluded_times.contains(start) && !excluded_dates.contains(&start.date())
        });
        starts.sort_unstable();
        starts.dedup();
    }

    let title = event.property("SUMMARY").map(|summary| summary.text());
    let title = title
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| "Untitled".to_owned());
    Some(
        starts
            .into_iter()
            .filter_map(|start| localize(start, &length, &zone, all_day, zones.local()))
            .filter(|when| when.touches(days))
            .map(|when| Event {
                title: title.clone(),
                when,
            })
            .collect(),
    )
}

fn length(event: &Component, start: &TimeValue, zones: &TimeZones) -> Length {
    let end = event
        .property("DTEND")
        .and_then(|end| TimeValue::parse(end, zones));
    let duration = event
        .value("DURATION")
        .and_then(|duration| duration.trim().parse::<Span>().ok())
        .filter(|span| !span.is_negative());
    match (start, end, duration) {
        (TimeValue::Date(first), Some(end), _) => {
            let end = end.wall_time(&TimeZone::UTC).date();
            Length::Days(i64::from((end - *first).get_days()).max(1))
        }
        (TimeValue::Date(first), None, Some(span)) => {
            let end = first.saturating_add(span);
            Length::Days(i64::from((end - *first).get_days()).max(1))
        }
        (TimeValue::Date(_), None, None) => Length::Days(1),
        (TimeValue::DateTime(..), Some(end), _) => {
            let utc = |value: &TimeValue| value.wall_time(&TimeZone::UTC);
            let duration = utc(&end).duration_since(utc(start));
            Length::Exact(duration.max(SignedDuration::ZERO))
        }
        (TimeValue::DateTime(..), None, Some(span)) => Length::Span(span),
        (TimeValue::DateTime(..), None, None) => Length::Exact(SignedDuration::ZERO),
    }
}

fn localize(
    start: DateTime,
    length: &Length,
    zone: &TimeZone,
    all_day: bool,
    local: &TimeZone,
) -> Option<When> {
    if all_day {
        let days = match length {
            Length::Days(days) => *days,
            Length::Exact(_) | Length::Span(_) => 1,
        };
        let first = start.date();
        return Some(When::AllDay {
            first,
            last: first.saturating_add((days - 1).days()),
        });
    }
    let start = zone.to_zoned_datetime(start).ok()?;
    let end = match length {
        Length::Days(days) => start.checked_add(days.days()),
        Length::Exact(duration) => start.checked_add(*duration),
        Length::Span(span) => start.checked_add(*span),
    }
    .ok()?;
    Some(When::Timed {
        start: start.with_time_zone(local.clone()).datetime(),
        end: end.with_time_zone(local.clone()).datetime(),
    })
}

/// Lists the starts within `window` that a recurrence rule produces.
///
/// The `rrule` crate is given clock times labeled as UTC. That leaves all time
/// zone handling to us, including zones it does not know.
fn recur(
    rule: &str,
    first: DateTime,
    zone: &TimeZone,
    all_day: bool,
    window: &RangeInclusive<DateTime>,
) -> Option<Vec<DateTime>> {
    let rule = rule
        .trim()
        .split(';')
        .filter(|part| !part.is_empty())
        .map(|part| match part.split_once('=') {
            Some((name, until)) if name.eq_ignore_ascii_case("UNTIL") => {
                let until = until_wall_time(until, zone, all_day)?;
                Some(format!("UNTIL={}Z", until.strftime("%Y%m%dT%H%M%S")))
            }
            _ => Some(part.to_owned()),
        })
        .collect::<Option<Vec<_>>>()?
        .join(";");
    let rule: RRule<Unvalidated> = rule.parse().ok()?;
    let found = rule
        .build(to_chrono(first)?)
        .ok()?
        .after(to_chrono(*window.start())?)
        .before(to_chrono(*window.end())?)
        .all(u16::MAX);
    Some(found.dates.into_iter().filter_map(from_chrono).collect())
}

/// `UNTIL` is usually in UTC, but may be a bare date, which includes that day.
fn until_wall_time(until: &str, zone: &TimeZone, all_day: bool) -> Option<DateTime> {
    let until = until.trim();
    let wall_time = match time::parse_date(until) {
        Some(date) => date.at(23, 59, 59, 0),
        None => match time::parse_datetime(until)? {
            (datetime, true) => time::convert(datetime, &TimeZone::UTC, zone),
            (datetime, false) => datetime,
        },
    };
    Some(if all_day {
        wall_time.date().at(0, 0, 0, 0)
    } else {
        wall_time
    })
}

fn to_chrono(at: DateTime) -> Option<chrono::DateTime<Tz>> {
    Tz::UTC
        .with_ymd_and_hms(
            i32::from(at.year()),
            at.month().try_into().ok()?,
            at.day().try_into().ok()?,
            at.hour().try_into().ok()?,
            at.minute().try_into().ok()?,
            at.second().try_into().ok()?,
        )
        .single()
}

fn from_chrono(at: chrono::DateTime<Tz>) -> Option<DateTime> {
    let small = |value: u32| i8::try_from(value).ok();
    Some(
        date(
            at.year().try_into().ok()?,
            small(at.month())?,
            small(at.day())?,
        )
        .at(
            small(at.hour())?,
            small(at.minute())?,
            small(at.second())?,
            0,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Error, parse};

    const NEW_YORK: &str = "America/New_York";

    /// Parses events for December 2026 and formats them as `title start/end`.
    fn december(zone: &str, events: &str) -> Vec<String> {
        between(zone, events, date(2026, 12, 1), date(2026, 12, 31))
    }

    fn between(zone: &str, events: &str, first: Date, last: Date) -> Vec<String> {
        let ical = format!("BEGIN:VCALENDAR\n{events}\nEND:VCALENDAR\n");
        let zone = TimeZone::get(zone).unwrap();
        let mut events = parse(ical.as_bytes(), first..=last, &zone).unwrap();
        events.sort_by_key(|event| match event.when {
            When::AllDay { first, .. } => first.at(0, 0, 0, 0),
            When::Timed { start, .. } => start,
        });
        events
            .into_iter()
            .map(|Event { title, when }| match when {
                When::AllDay { first, last } => {
                    format!(
                        "{title} {}/{}",
                        first.strftime("%m-%d"),
                        last.strftime("%m-%d")
                    )
                }
                When::Timed { start, end } => format!(
                    "{title} {}/{}",
                    start.strftime("%m-%dT%H:%M"),
                    end.strftime("%m-%dT%H:%M")
                ),
            })
            .collect()
    }

    fn event(lines: &str) -> String {
        format!("BEGIN:VEVENT\nUID:1\nSUMMARY:A\n{lines}\nEND:VEVENT")
    }

    #[test]
    fn converts_times_to_the_local_zone() {
        let utc = event("DTSTART:20261222T010000Z\nDTEND:20261222T020000Z");
        assert_eq!(december(NEW_YORK, &utc), ["A 12-21T20:00/12-21T21:00"]);

        let berlin = event("DTSTART;TZID=Europe/Berlin:20261222T180000\nDURATION:PT1H30M");
        assert_eq!(december(NEW_YORK, &berlin), ["A 12-22T12:00/12-22T13:30"]);

        let floating = event("DTSTART:20261222T090000\nDTEND:20261222T100000");
        assert_eq!(december(NEW_YORK, &floating), ["A 12-22T09:00/12-22T10:00"]);
    }

    #[test]
    fn all_day_events_ignore_time_zones() {
        let days = event("DTSTART;VALUE=DATE:20261224\nDTEND;VALUE=DATE:20261227");
        for zone in ["Pacific/Auckland", "Pacific/Honolulu"] {
            assert_eq!(december(zone, &days), ["A 12-24/12-26"]);
        }
        let one = event("DTSTART;VALUE=DATE:20261224");
        assert_eq!(december(NEW_YORK, &one), ["A 12-24/12-24"]);
    }

    #[test]
    fn includes_only_events_touching_the_range() {
        let events = [
            "DTSTART;VALUE=DATE:20261128\nDTEND;VALUE=DATE:20261201",
            "DTSTART;VALUE=DATE:20261128\nDTEND;VALUE=DATE:20261202",
            "DTSTART:20261130T220000\nDTEND:20261201T000000",
            "DTSTART:20261130T220000\nDTEND:20261201T010000",
            "DTSTART:20270101T000000\nDTEND:20270101T010000",
        ]
        .map(event)
        .join("\n");
        assert_eq!(
            december(NEW_YORK, &events),
            ["A 11-28/12-01", "A 11-30T22:00/12-01T01:00"]
        );
    }

    #[test]
    fn recurring_events_keep_their_clock_time_across_dst() {
        // US daylight saving time ends on 2026-11-01, Germany's on 2026-10-25.
        let weekly = |zone| {
            event(&format!(
                "DTSTART;TZID={zone}:20260907T090000\nDTEND;TZID={zone}:20260907T093000\n\
                RRULE:FREQ=WEEKLY;BYDAY=MO"
            ))
        };
        let (first, last) = (date(2026, 10, 19), date(2026, 11, 2));
        assert_eq!(
            between(NEW_YORK, &weekly(NEW_YORK), first, last),
            [
                "A 10-19T09:00/10-19T09:30",
                "A 10-26T09:00/10-26T09:30",
                "A 11-02T09:00/11-02T09:30"
            ]
        );
        assert_eq!(
            between(NEW_YORK, &weekly("Europe/Berlin"), first, last),
            [
                "A 10-19T03:00/10-19T03:30",
                "A 10-26T04:00/10-26T04:30",
                "A 11-02T03:00/11-02T03:30"
            ]
        );
    }

    #[test]
    fn until_is_inclusive_in_the_events_zone() {
        // 2026-12-16 at 20:00 in New York is 01:00 UTC on the 17th.
        let start = "DTSTART;TZID=America/New_York:20261202T200000\n";
        let expected = [
            "A 12-02T20:00/12-02T20:00",
            "A 12-09T20:00/12-09T20:00",
            "A 12-16T20:00/12-16T20:00",
        ];
        for until in ["20261217T010000Z", "20261216"] {
            let rule = event(&format!("{start}RRULE:FREQ=WEEKLY;UNTIL={until}"));
            assert_eq!(december(NEW_YORK, &rule), expected, "{until}");
        }
        let all_day = event("DTSTART;VALUE=DATE:20261229\nRRULE:FREQ=DAILY;UNTIL=20261230");
        assert_eq!(
            december(NEW_YORK, &all_day),
            ["A 12-29/12-29", "A 12-30/12-30"]
        );
    }

    #[test]
    fn count_starts_from_the_first_occurrence() {
        let rule = event("DTSTART;VALUE=DATE:20261128\nRRULE:FREQ=DAILY;COUNT=5");
        assert_eq!(
            december(NEW_YORK, &rule),
            ["A 12-01/12-01", "A 12-02/12-02"]
        );
    }

    #[test]
    fn finds_long_recurring_events_under_way() {
        let rule =
            event("DTSTART;VALUE=DATE:20251120\nDTEND;VALUE=DATE:20251210\nRRULE:FREQ=YEARLY");
        assert_eq!(december(NEW_YORK, &rule), ["A 11-20/12-09"]);
    }

    #[test]
    fn applies_exceptions_and_extra_dates() {
        let rule = event(
            "DTSTART;TZID=America/New_York:20261201T090000\nRRULE:FREQ=DAILY;COUNT=5\n\
            EXDATE;TZID=America/New_York:20261202T090000,20261203T090000\n\
            EXDATE:20261204T140000Z\nRDATE;TZID=America/New_York:20261220T100000",
        );
        assert_eq!(
            december(NEW_YORK, &rule),
            [
                "A 12-01T09:00/12-01T09:00",
                "A 12-05T09:00/12-05T09:00",
                "A 12-20T10:00/12-20T10:00"
            ]
        );
    }

    #[test]
    fn applies_edited_and_cancelled_occurrences() {
        let master =
            event("DTSTART;TZID=America/New_York:20261201T090000\nRRULE:FREQ=DAILY;COUNT=3");
        let moved = "BEGIN:VEVENT\nUID:1\nSUMMARY:Moved\nRECURRENCE-ID:20261202T140000Z\n\
            DTSTART;TZID=America/New_York:20261210T110000\nEND:VEVENT";
        let cancelled = event(
            "RECURRENCE-ID;TZID=America/New_York:20261203T090000\n\
            DTSTART;TZID=America/New_York:20261203T090000\nSTATUS:CANCELLED",
        );
        assert_eq!(
            december(NEW_YORK, &format!("{moved}\n{master}\n{cancelled}")),
            ["A 12-01T09:00/12-01T09:00", "Moved 12-10T11:00/12-10T11:00"]
        );
    }

    #[test]
    fn skips_bad_events_but_keeps_the_rest() {
        let events = [
            event("DTSTART:garbage"),
            event("DESCRIPTION:no start"),
            event("DTSTART;VALUE=DATE:20261205\nRRULE:FREQ=SOMETIMES"),
        ]
        .join("\n");
        assert_eq!(december(NEW_YORK, &events), ["A 12-05/12-05"]);
    }

    #[test]
    fn rejects_other_data() {
        let day = date(2026, 12, 1);
        let result = parse(b"<html>Sign in</html>", day..=day, &TimeZone::UTC);
        assert_eq!(result, Err(Error::NotACalendar));
    }
}
