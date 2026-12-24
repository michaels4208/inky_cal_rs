//! Fetches current weather and a daily forecast from Open-Meteo.
//!
//! The service (<https://open-meteo.com>) needs no account. It is free for
//! non-commercial use, and its data is licensed under CC BY 4.0.

use std::{error, fmt};

use jiff::civil::Date;
use serde::Deserialize;

const FORECAST_DAYS: u8 = 7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Location {
    /// Degrees north, from -90 to 90.
    pub latitude: f64,
    /// Degrees east, from -180 to 180.
    pub longitude: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    /// Fahrenheit, miles per hour and inches.
    Imperial,
    /// Celsius, kilometers per hour, millimeters of rain and centimeters of snow.
    Metric,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    pub speed: f64,
    /// The compass direction that the wind comes from; 0 is north, 90 is east.
    pub from_degrees: f64,
}

/// All values are in the requested units.
#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub temperature: f64,
    pub feels_like: f64,
    pub wind: Wind,
    pub condition: Condition,
    /// Daily forecasts in date order, starting today at the location.
    pub daily: Vec<DailyForecast>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DailyForecast {
    pub date: Date,
    pub high: f64,
    pub low: f64,
    /// The most severe condition of the day.
    pub condition: Condition,
    /// The chance of any rain or snow, in percent.
    pub precipitation_chance: Option<u8>,
    /// Total rain and melted snow.
    pub precipitation: f64,
    /// Depth of new snow.
    pub snowfall: f64,
    /// The strongest wind of the day, with the day's main direction.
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
    /// Groups the WMO weather codes that Open-Meteo uses.
    fn from_wmo_code(code: u8) -> Self {
        match code {
            0 | 1 => Condition::Clear,
            2 => Condition::PartlyCloudy,
            45 | 48 => Condition::Fog,
            51..=67 | 80..=82 => Condition::Rain,
            71..=77 | 85 | 86 => Condition::Snow,
            95..=99 => Condition::Thunderstorm,
            // 3 is overcast. Nothing else is documented.
            _ => Condition::Cloudy,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidLocation,
    Download(http_get::Error),
    /// The response was not in the expected format.
    InvalidResponse(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidLocation => write!(
                f,
                "latitude must be from -90 to 90 and longitude from -180 to 180"
            ),
            Error::Download(error) => error.fmt(f),
            Error::InvalidResponse(reason) => {
                write!(f, "unexpected response from Open-Meteo: {reason}")
            }
        }
    }
}

impl error::Error for Error {}

/// Downloads the weather for a location.
///
/// The location is rounded to about 1 km, which is as fine as the forecasts are,
/// so that the exact one is not shared.
pub fn fetch(location: Location, units: Units) -> Result<Weather, Error> {
    let json = http_get::get(&url(location, units)?).map_err(Error::Download)?;
    parse(&json)
}

fn url(location: Location, units: Units) -> Result<String, Error> {
    let Location {
        latitude,
        longitude,
    } = location;
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        return Err(Error::InvalidLocation);
    }
    let units = match units {
        Units::Imperial => {
            "&temperature_unit=fahrenheit&wind_speed_unit=mph&precipitation_unit=inch"
        }
        Units::Metric => "&temperature_unit=celsius&wind_speed_unit=kmh&precipitation_unit=mm",
    };
    Ok(format!(
        "https://api.open-meteo.com/v1/forecast\
         ?latitude={latitude:.2}&longitude={longitude:.2}\
         &current=temperature_2m,apparent_temperature,weather_code,\
         wind_speed_10m,wind_direction_10m\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,\
         precipitation_probability_max,precipitation_sum,snowfall_sum,\
         wind_speed_10m_max,wind_direction_10m_dominant\
         {units}&timezone=auto&forecast_days={FORECAST_DAYS}"
    ))
}

#[derive(Deserialize)]
struct Response {
    current: Current,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    apparent_temperature: f64,
    weather_code: u8,
    wind_speed_10m: f64,
    wind_direction_10m: f64,
}

/// Parallel arrays with one entry per day. Values can be null.
#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    weather_code: Vec<Option<u8>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    precipitation_probability_max: Vec<Option<u8>>,
    precipitation_sum: Vec<Option<f64>>,
    snowfall_sum: Vec<Option<f64>>,
    wind_speed_10m_max: Vec<Option<f64>>,
    wind_direction_10m_dominant: Vec<Option<f64>>,
}

fn parse(json: &[u8]) -> Result<Weather, Error> {
    let Response { current, daily } =
        serde_json::from_slice(json).map_err(|e| Error::InvalidResponse(e.to_string()))?;

    let mut forecasts = Vec::new();
    for (i, date) in daily.time.iter().enumerate() {
        let date = date
            .parse()
            .map_err(|_| Error::InvalidResponse(format!("bad date {date:?}")))?;
        // Leave out days without the basics.
        let (Some(code), Some(high), Some(low)) = (
            at(&daily.weather_code, i),
            at(&daily.temperature_2m_max, i),
            at(&daily.temperature_2m_min, i),
        ) else {
            continue;
        };
        let wind_speed = at(&daily.wind_speed_10m_max, i);
        let wind_direction = at(&daily.wind_direction_10m_dominant, i);
        forecasts.push(DailyForecast {
            date,
            high,
            low,
            condition: Condition::from_wmo_code(code),
            precipitation_chance: at(&daily.precipitation_probability_max, i),
            precipitation: at(&daily.precipitation_sum, i).unwrap_or(0.0),
            snowfall: at(&daily.snowfall_sum, i).unwrap_or(0.0),
            wind: wind_speed
                .zip(wind_direction)
                .map(|(speed, from_degrees)| Wind {
                    speed,
                    from_degrees,
                }),
        });
    }
    Ok(Weather {
        temperature: current.temperature_2m,
        feels_like: current.apparent_temperature,
        wind: Wind {
            speed: current.wind_speed_10m,
            from_degrees: current.wind_direction_10m,
        },
        condition: Condition::from_wmo_code(current.weather_code),
        daily: forecasts,
    })
}

fn at<T: Copy>(values: &[Option<T>], index: usize) -> Option<T> {
    values.get(index).copied().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn parses_a_response() {
        // Shortened from a real response, with one value replaced by null.
        let json = br#"{"latitude":40.710335,"timezone":"America/New_York",
            "current":{"time":"2026-12-22T03:45","interval":900,"temperature_2m":34.5,
                "apparent_temperature":26.8,"weather_code":0,"wind_speed_10m":6.0,
                "wind_direction_10m":285},
            "daily":{"time":["2026-12-22","2026-12-23","2026-12-24"],
                "weather_code":[3,51,81],"temperature_2m_max":[46.5,null,58.9],
                "temperature_2m_min":[31.7,32.0,49.3],
                "precipitation_probability_max":[null,50,100],
                "precipitation_sum":[0.0,0.025,3.038],"snowfall_sum":[0.0,0.0,0.0],
                "wind_speed_10m_max":[null,18.4,31.1],
                "wind_direction_10m_dominant":[247,143,169]}}"#;
        assert_eq!(
            parse(json).unwrap(),
            Weather {
                temperature: 34.5,
                feels_like: 26.8,
                wind: Wind {
                    speed: 6.0,
                    from_degrees: 285.0,
                },
                condition: Condition::Clear,
                daily: vec![
                    DailyForecast {
                        date: date(2026, 12, 22),
                        high: 46.5,
                        low: 31.7,
                        condition: Condition::Cloudy,
                        precipitation_chance: None,
                        precipitation: 0.0,
                        snowfall: 0.0,
                        wind: None,
                    },
                    DailyForecast {
                        date: date(2026, 12, 24),
                        high: 58.9,
                        low: 49.3,
                        condition: Condition::Rain,
                        precipitation_chance: Some(100),
                        precipitation: 3.038,
                        snowfall: 0.0,
                        wind: Some(Wind {
                            speed: 31.1,
                            from_degrees: 169.0,
                        }),
                    },
                ],
            }
        );
    }

    #[test]
    fn rejects_unexpected_responses() {
        for json in ["<html>", "{}"] {
            let result = parse(json.as_bytes());
            assert!(matches!(result, Err(Error::InvalidResponse(_))), "{json}");
        }
    }

    #[test]
    fn groups_weather_codes() {
        let groups: [(Condition, &[u8]); 7] = [
            (Condition::Clear, &[0, 1]),
            (Condition::PartlyCloudy, &[2]),
            (Condition::Cloudy, &[3]),
            (Condition::Fog, &[45, 48]),
            (
                Condition::Rain,
                &[51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 80, 81, 82],
            ),
            (Condition::Snow, &[71, 73, 75, 77, 85, 86]),
            (Condition::Thunderstorm, &[95, 96, 97, 99]),
        ];
        for (condition, codes) in groups {
            for &code in codes {
                assert_eq!(Condition::from_wmo_code(code), condition, "{code}");
            }
        }
    }

    #[test]
    fn rounds_and_checks_the_location() {
        let url = |latitude, longitude| {
            let location = Location {
                latitude,
                longitude,
            };
            url(location, Units::Metric)
        };
        let valid = url(40.712776, -74.005974).unwrap();
        assert!(
            valid.contains("?latitude=40.71&longitude=-74.01&"),
            "{valid}"
        );
        assert!(valid.contains("&temperature_unit=celsius&"), "{valid}");
        for (latitude, longitude) in [(91.0, 0.0), (0.0, -181.0), (f64::NAN, 0.0)] {
            assert_eq!(url(latitude, longitude), Err(Error::InvalidLocation));
        }
    }
}
