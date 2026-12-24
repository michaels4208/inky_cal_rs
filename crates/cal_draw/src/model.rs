use inky_draw::Color;
use jiff::{
    ToSpan,
    civil::{Date, DateTime, Weekday},
};

/// Everything needed to draw one screen. All times are local.
#[derive(Clone, Debug)]
pub struct Calendar {
    pub now: DateTime,
    /// In any order.
    pub events: Vec<Event>,
    pub weather: Option<Weather>,
    pub options: Options,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub title: String,
    pub when: When,
    /// Marks the event, e.g. to tell calendars apart.
    pub color: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Whole days, including `last`. Note that iCal's `DTEND` is the day after.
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
    /// The first and last day, if this is drawn as a bar across whole days:
    /// all-day events, and timed ones lasting 24 hours or more.
    pub(crate) fn bar(self) -> Option<(Date, Date)> {
        match self {
            When::AllDay { first, last } => Some((first, last.max(first))),
            When::Timed { start, end } if end >= start.saturating_add(24.hours()) => {
                // An event ending at midnight does not touch the next day.
                Some((start.date(), end.saturating_sub(1.nanosecond()).date()))
            }
            When::Timed { .. } => None,
        }
    }

    /// Sorts by day, then all-day events (longest first), then by start time.
    pub(crate) fn sort_key(self) -> impl Ord {
        match (self.bar(), self) {
            (Some((first, last)), _) => (first, 0, std::cmp::Reverse(last), None),
            (None, When::Timed { start, .. }) => {
                let day = start.date();
                (day, 1, std::cmp::Reverse(day), Some(start))
            }
            (None, When::AllDay { .. }) => unreachable!("all-day events are bars"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub grid: GridRange,
    pub week_start: Weekday,
    pub time_format: TimeFormat,
    /// The most lines of text for an event, where its day has room. Events that
    /// span several days always have one.
    pub event_lines: u8,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            grid: GridRange::Month,
            week_start: Weekday::Sunday,
            time_format: TimeFormat::TwelveHour,
            event_lines: 2,
        }
    }
}

/// Which days the calendar grid covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridRange {
    /// Every week of the current month.
    Month,
    /// This many weeks (1 to 6), starting with the current one.
    Weeks(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeFormat {
    TwelveHour,
    TwentyFourHour,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    /// The units of all values. Used only to label them.
    pub units: Units,
    pub current: CurrentWeather,
    /// Daily forecasts in date order. The first seven from today on are shown.
    pub daily: Vec<DailyForecast>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    /// Fahrenheit, miles per hour and inches.
    Imperial,
    /// Celsius, kilometers per hour, millimeters of rain and centimeters of snow.
    Metric,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wind {
    pub speed: i32,
    /// The compass direction that the wind comes from; 0 is north, 90 is east.
    pub from_degrees: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurrentWeather {
    pub temperature: i32,
    pub feels_like: i32,
    pub wind: Wind,
    pub condition: Condition,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DailyForecast {
    pub date: Date,
    pub high: i32,
    pub low: i32,
    pub condition: Condition,
    /// The chance of any rain or snow, in percent.
    pub precipitation_chance: Option<u8>,
    /// Total rain and melted snow.
    pub precipitation: f64,
    /// Depth of new snow.
    pub snowfall: f64,
    /// The strongest wind of the day.
    pub wind: Option<Wind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Rain,
    Thunderstorm,
    Snow,
}

impl Condition {
    pub const ALL: [Condition; 7] = [
        Condition::Clear,
        Condition::PartlyCloudy,
        Condition::Cloudy,
        Condition::Fog,
        Condition::Rain,
        Condition::Thunderstorm,
        Condition::Snow,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Condition::Clear => "Clear",
            Condition::PartlyCloudy => "Partly cloudy",
            Condition::Cloudy => "Cloudy",
            Condition::Fog => "Fog",
            Condition::Rain => "Rain",
            Condition::Thunderstorm => "Storms",
            Condition::Snow => "Snow",
        }
    }
}
