//! Fetches the events and weather, and shows them on the Inky display.
//!
//! It updates the display once and exits. `deploy/inky_cal.timer` runs it every
//! hour. If a calendar cannot be downloaded, the display is left as it was.

use std::{env, error::Error, path::Path, process::ExitCode, thread, time::Duration};

use cal_data::{Config, LiveData};
use cal_draw::Frame;

/// The network is often not ready right after the Raspberry Pi starts.
const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(60),
];

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let (Some(config), None) = (args.next(), args.next()) else {
        eprintln!("Usage: inky_cal <calendars.toml>");
        return ExitCode::from(2);
    };
    match run(Path::new(&config)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(config: &Path) -> Result<(), Box<dyn Error>> {
    let config = Config::read(config)?;
    let data = fetch_with_retries(|| config.fetch(), thread::sleep)?;
    // Read the time last, as fetching can take minutes.
    let calendar = cal_data::calendar(&data, cal_data::local_now()?, config.options())?;
    show(&cal_draw::draw(&calendar))
}

/// Retries if anything is missing. In the end, settles for missing weather but
/// not for missing calendars.
fn fetch_with_retries(
    mut fetch: impl FnMut() -> Result<LiveData, Box<dyn Error>>,
    mut sleep: impl FnMut(Duration),
) -> Result<LiveData, Box<dyn Error>> {
    for delay in RETRY_DELAYS {
        let problem = match fetch() {
            Ok(LiveData {
                weather_error: Some(error),
                ..
            }) => format!("weather: {error}"),
            Ok(data) => return Ok(data),
            Err(error) => error.to_string(),
        };
        eprintln!("{problem}; trying again in {} s", delay.as_secs());
        sleep(delay);
    }
    let data = fetch()?;
    if let Some(error) = &data.weather_error {
        eprintln!("Showing no weather: {error}");
    }
    Ok(data)
}

#[cfg(target_os = "linux")]
fn show(frame: &Frame) -> Result<(), Box<dyn Error>> {
    Ok(inky_draw::Panel::open()?.show(frame)?)
}

#[cfg(not(target_os = "linux"))]
fn show(_frame: &Frame) -> Result<(), Box<dyn Error>> {
    Err("the display only works on a Raspberry Pi; use cal_viewer here".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(weather_error: Option<&str>) -> LiveData {
        let mut data = LiveData::default();
        data.weather_error = weather_error.map(Into::into);
        data
    }

    /// Runs with the given results, and returns the outcome and number of waits.
    fn attempt(
        results: Vec<Result<LiveData, Box<dyn Error>>>,
    ) -> (Result<LiveData, String>, usize) {
        let mut results = results.into_iter();
        let mut waits = 0;
        let outcome = fetch_with_retries(|| results.next().unwrap(), |_| waits += 1);
        (outcome.map_err(|e| e.to_string()), waits)
    }

    #[test]
    fn stops_once_everything_is_fetched() {
        let (outcome, waits) = attempt(vec![
            Err("offline".into()),
            Ok(data(Some("offline"))),
            Ok(data(None)),
        ]);
        assert!(outcome.is_ok_and(|data| data.weather_error.is_none()));
        assert_eq!(waits, 2);
    }

    #[test]
    fn settles_for_missing_weather_only() {
        let (outcome, waits) = attempt((0..4).map(|_| Ok(data(Some("down")))).collect());
        assert!(outcome.is_ok());
        assert_eq!(waits, 3);

        let (outcome, _) = attempt((0..4).map(|_| Err("down".into())).collect());
        assert_eq!(outcome.err().as_deref(), Some("down"));
    }
}
