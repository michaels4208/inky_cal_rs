//! Reads the config file, and fetches the events and weather to draw.

use std::{error::Error, fs, ops::RangeInclusive, path::Path, thread};

use cal_draw::{
    Calendar, Color, Condition, CurrentWeather, DailyForecast, Event, GridRange, Options,
    TimeFormat, Units, Weather, When, Wind,
};
use jiff::{
    Timestamp,
    civil::{Date, DateTime, Weekday},
    tz::TimeZone,
};
use serde::Deserialize;

/// The config file. See `calendars.example.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    calendar: Vec<CalendarConfig>,
    weather: Option<WeatherConfig>,
    #[serde(default)]
    display: DisplayConfig,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct DisplayConfig {
    /// Show this many weeks from the current one, instead of the month.
    weeks: Option<u8>,
    monday_first: bool,
    twenty_four_hour: bool,
    /// The most lines of text for an event.
    event_lines: Option<u8>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct WeatherConfig {
    latitude: f64,
    longitude: f64,
    units: UnitsName,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum UnitsName {
    /// Also uses mph and inches.
    Fahrenheit,
    /// Also uses km/h, mm and cm.
    Celsius,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CalendarConfig {
    url: String,
    color: ColorName,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ColorName {
    Black,
    White,
    Yellow,
    Red,
    Blue,
    Green,
}

impl From<ColorName> for Color {
    fn from(name: ColorName) -> Self {
        match name {
            ColorName::Black => Color::Black,
            ColorName::White => Color::White,
            ColorName::Yellow => Color::Yellow,
            ColorName::Red => Color::Red,
            ColorName::Blue => Color::Blue,
            ColorName::Green => Color::Green,
        }
    }
}

/// Downloaded calendars and weather. The default has neither.
#[derive(Clone, Default, PartialEq)]
pub struct LiveData {
    feeds: Vec<Feed>,
    weather: Option<Weather>,
    /// Why the weather is missing, if it could not be downloaded.
    pub weather_error: Option<String>,
}

#[derive(Clone, PartialEq)]
struct Feed {
    color: Color,
    ical: Vec<u8>,
}

impl Config {
    pub fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("could not read {}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{} is not valid: {e}", path.display()).into())
    }

    fn parse(text: &str) -> Result<Self, String> {
        // Only the message: the full error quotes the file, which has private links.
        let config: Self = toml::from_str(text).map_err(|e| e.message().to_owned())?;
        let display = &config.display;
        for (name, value) in [
            ("weeks", display.weeks),
            ("event_lines", display.event_lines),
        ] {
            if value.is_some_and(|value| !(1..=6).contains(&value)) {
                return Err(format!("{name} must be from 1 to 6"));
            }
        }
        Ok(config)
    }

    pub fn options(&self) -> Options {
        Options {
            grid: self
                .display
                .weeks
                .map_or(GridRange::Month, GridRange::Weeks),
            week_start: if self.display.monday_first {
                Weekday::Monday
            } else {
                Weekday::Sunday
            },
            time_format: if self.display.twenty_four_hour {
                TimeFormat::TwentyFourHour
            } else {
                TimeFormat::TwelveHour
            },
            event_lines: self
                .display
                .event_lines
                .unwrap_or(Options::default().event_lines),
        }
    }

    /// Downloads everything at the same time.
    ///
    /// Fails if any calendar does, since missing events would be misleading.
    /// Missing weather is obvious, so that is only noted in the result.
    pub fn fetch(&self) -> Result<LiveData, Box<dyn Error>> {
        thread::scope(|scope| {
            let weather = self
                .weather
                .map(|weather| scope.spawn(move || fetch_weather(weather)));
            let downloads: Vec<_> = self
                .calendar
                .iter()
                .map(|calendar| scope.spawn(|| ical_fetch::fetch(&calendar.url)))
                .collect();
            let feeds = self
                .calendar
                .iter()
                .zip(downloads)
                .enumerate()
                .map(|(i, (calendar, download))| {
                    let ical = download
                        .join()
                        .map_err(|_| "a download thread panicked")?
                        .map_err(|e| format!("calendar {}: {e}", i + 1))?;
                    Ok(Feed {
                        color: calendar.color.into(),
                        ical,
                    })
                })
                .collect::<Result<_, Box<dyn Error>>>()?;
            let weather = weather
                .map(|weather| weather.join().map_err(|_| "a download thread panicked"))
                .transpose()?;
            let (weather, weather_error) = match weather {
                Some(Ok(weather)) => (Some(weather), None),
                Some(Err(error)) => (None, Some(error.to_string())),
                None => (None, None),
            };
            Ok(LiveData {
                feeds,
                weather,
                weather_error,
            })
        })
    }
}

/// The current time in the computer's time zone.
pub fn local_now() -> Result<DateTime, Box<dyn Error>> {
    Ok(Timestamp::now()
        .to_zoned_datetime(local_time_zone()?)
        .datetime())
}

/// Fails if the time zone is not known, instead of assuming UTC.
fn local_time_zone() -> Result<TimeZone, Box<dyn Error>> {
    TimeZone::try_system()
        .map_err(|e| format!("could not find the computer's time zone: {e}").into())
}

fn fetch_weather(config: WeatherConfig) -> Result<Weather, weather_fetch::Error> {
    let location = weather_fetch::Location {
        latitude: config.latitude,
        longitude: config.longitude,
    };
    let (units, fetch_units) = match config.units {
        UnitsName::Fahrenheit => (Units::Imperial, weather_fetch::Units::Imperial),
        UnitsName::Celsius => (Units::Metric, weather_fetch::Units::Metric),
    };
    let weather = weather_fetch::fetch(location, fetch_units)?;
    Ok(Weather {
        units,
        current: CurrentWeather {
            temperature: weather.temperature.round() as i32,
            feels_like: weather.feels_like.round() as i32,
            wind: wind(weather.wind),
            condition: condition(weather.condition),
        },
        daily: weather
            .daily
            .into_iter()
            .map(|day| DailyForecast {
                date: day.date,
                high: day.high.round() as i32,
                low: day.low.round() as i32,
                condition: condition(day.condition),
                precipitation_chance: day.precipitation_chance,
                precipitation: day.precipitation,
                snowfall: day.snowfall,
                wind: day.wind.map(wind),
            })
            .collect(),
    })
}

fn wind(wind: weather_fetch::Wind) -> Wind {
    Wind {
        speed: wind.speed.round() as i32,
        from_degrees: wind.from_degrees.round() as i32,
    }
}

fn condition(condition: weather_fetch::Condition) -> Condition {
    match condition {
        weather_fetch::Condition::Clear => Condition::Clear,
        weather_fetch::Condition::PartlyCloudy => Condition::PartlyCloudy,
        weather_fetch::Condition::Cloudy => Condition::Cloudy,
        weather_fetch::Condition::Fog => Condition::Fog,
        weather_fetch::Condition::Rain => Condition::Rain,
        weather_fetch::Condition::Thunderstorm => Condition::Thunderstorm,
        weather_fetch::Condition::Snow => Condition::Snow,
    }
}

/// Builds the calendar for `now`. The weather is left out when previewing days
/// that the forecast does not cover.
pub fn calendar(
    data: &LiveData,
    now: DateTime,
    options: Options,
) -> Result<Calendar, Box<dyn Error>> {
    let covers_today = |weather: &&Weather| weather.daily.iter().any(|day| day.date == now.date());
    Ok(Calendar {
        now,
        events: events(&data.feeds, cal_draw::visible_days(now.date(), &options))?,
        weather: data.weather.as_ref().filter(covers_today).cloned(),
        options,
    })
}

/// Lists the events of all feeds that touch `days`, in the computer's time zone.
fn events(feeds: &[Feed], days: RangeInclusive<Date>) -> Result<Vec<Event>, Box<dyn Error>> {
    let time_zone = local_time_zone()?;
    let mut events = Vec::new();
    for (i, feed) in feeds.iter().enumerate() {
        let found = ical_fetch::parse(&feed.ical, days.clone(), &time_zone)
            .map_err(|e| format!("calendar {}: {e}", i + 1))?;
        events.extend(found.into_iter().map(|event| Event {
            title: event.title,
            when: match event.when {
                ical_fetch::When::AllDay { first, last } => When::AllDay { first, last },
                ical_fetch::When::Timed { start, end } => When::Timed { start, end },
            },
            color: feed.color,
        }));
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn example_config_is_valid() {
        let config = Config::parse(include_str!("../../../calendars.example.toml")).unwrap();
        assert_eq!(config.calendar.len(), 2);
        assert!(config.weather.is_some());
        assert_eq!(config.options(), Options::default());
    }

    #[test]
    fn only_calendars_are_needed() {
        let text = "[[calendar]]\nurl = \"https://example.com\"\ncolor = \"red\"";
        let config = Config::parse(text).unwrap();
        assert!(config.weather.is_none());
        assert_eq!(config.options(), Options::default());
    }

    #[test]
    fn reads_display_options() {
        let text =
            "[display]\nweeks = 4\nmonday_first = true\ntwenty_four_hour = true\nevent_lines = 3";
        let expected = Options {
            grid: GridRange::Weeks(4),
            week_start: Weekday::Monday,
            time_format: TimeFormat::TwentyFourHour,
            event_lines: 3,
        };
        assert_eq!(Config::parse(text).unwrap().options(), expected);
        assert!(Config::parse("[display]\nweeks = 7").is_err());
        assert!(Config::parse("[display]\nevent_lines = 0").is_err());
    }

    #[test]
    fn errors_do_not_reveal_links() {
        for text in [
            "[[calendar]]\nurl = \"https://secret\"\ncolor = \"pink\"",
            "[[calendar]]\nurl = https://secret",
        ] {
            let error = Config::parse(text).err().unwrap();
            assert!(!error.contains("secret"), "{error}");
        }
    }

    #[test]
    fn hides_weather_for_days_without_a_forecast() {
        let today = date(2026, 12, 22);
        let calm = Wind {
            speed: 0,
            from_degrees: 0,
        };
        let data = LiveData {
            feeds: Vec::new(),
            weather: Some(Weather {
                units: Units::Imperial,
                current: CurrentWeather {
                    temperature: 30,
                    feels_like: 30,
                    wind: calm,
                    condition: Condition::Clear,
                },
                daily: vec![DailyForecast {
                    date: today,
                    high: 35,
                    low: 20,
                    condition: Condition::Clear,
                    precipitation_chance: None,
                    precipitation: 0.0,
                    snowfall: 0.0,
                    wind: None,
                }],
            }),
            weather_error: None,
        };
        let shows_weather = |date: Date| {
            let calendar = calendar(&data, date.at(9, 0, 0, 0), Options::default());
            calendar.unwrap().weather.is_some()
        };
        assert!(shows_weather(today));
        assert!(!shows_weather(date(2027, 2, 1)));
    }
}
