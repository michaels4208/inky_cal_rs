//! Draws the weather column: current conditions, then a row for each day.

use embedded_graphics::{
    prelude::*,
    primitives::{Line, PrimitiveStyle, Rectangle},
};
use jiff::civil::Date;

use crate::{
    canvas::{
        Align, BLACK, BLUE, BODY, BODY_BOLD, Canvas, HUGE, HUGE_DEGREE, RED, SMALL, TITLE,
        TITLE_BOLD, format_date, text_width,
    },
    model::{Condition, CurrentWeather, DailyForecast, Units, Weather, Wind},
    weather_icon,
};

const MARGIN: i32 = 5;
const DAYS: usize = 7;
const DAY_HEIGHT: i32 = 52;
/// Where the text to the right of the icons starts.
const TEXT_LEFT: i32 = 100;

pub fn draw(canvas: &mut Canvas, weather: &Weather, today: Date, area: Rectangle) {
    draw_current(canvas, weather.current, weather.units);

    let days = weather.daily.iter().filter(|day| day.date >= today);
    let mut top = area.size.height as i32 - DAYS as i32 * DAY_HEIGHT;
    for day in days.take(DAYS) {
        let line = Line::new(
            Point::new(0, top),
            Point::new(area.size.width as i32 - 1, top),
        );
        canvas.paint(&line.into_styled(PrimitiveStyle::with_stroke(BLACK, 1)));
        let right = area.size.width as i32 - MARGIN;
        draw_day(canvas, day, weather.units, day.date == today, top, right);
        top += DAY_HEIGHT;
    }
}

fn draw_current(canvas: &mut Canvas, current: CurrentWeather, units: Units) {
    weather_icon::draw(canvas, current.condition, Point::new(10, 8), 72);
    let label = current.condition.label();
    canvas.text(&BODY, label, Point::new(47, 103), Align::Center, BLACK);

    let temperature = current.temperature.to_string();
    let at = Point::new(TEXT_LEFT, 64);
    canvas.text(&HUGE, &temperature, at, Align::Left, BLACK);
    // This font is 7 px shorter, so raise it to line up with the top.
    let at = at + Point::new(text_width(&HUGE, &temperature), -7);
    canvas.text(&HUGE_DEGREE, "°", at, Align::Left, BLACK);

    let mut line = |font, text: &str, y| {
        canvas.text(font, text, Point::new(TEXT_LEFT, y), Align::Left, BLACK);
    };
    line(&BODY, &format!("Feels like {}°", current.feels_like), 86);
    line(
        &BODY,
        &format!("Wind {}", format_wind(current.wind, units)),
        104,
    );
}

fn draw_day(
    canvas: &mut Canvas,
    day: &DailyForecast,
    units: Units,
    is_today: bool,
    top: i32,
    right: i32,
) {
    let (first_line, second_line) = (top + 22, top + 43);
    let (name, color) = if is_today {
        ("Today".to_owned(), RED)
    } else {
        (format_date(day.date, "%a"), BLACK)
    };
    let at = Point::new(MARGIN, top + 32);
    canvas.text(&BODY_BOLD, &name, at, Align::Left, color);
    weather_icon::draw(canvas, day.condition, Point::new(60, top + 8), 36);

    let mut text = |font, text: &str, x, y, align, color| {
        canvas.text(font, text, Point::new(x, y), align, color);
    };
    let high = format!("{}°", day.high);
    text(
        &TITLE_BOLD,
        &high,
        TEXT_LEFT,
        first_line,
        Align::Left,
        BLACK,
    );
    let low = format!("{}°", day.low);
    text(
        &TITLE,
        &low,
        low_left(&high),
        first_line,
        Align::Left,
        BLACK,
    );
    if let Some(wind) = day.wind {
        let wind = format_wind(wind, units);
        text(&SMALL, &wind, TEXT_LEFT, second_line, Align::Left, BLACK);
    }

    if let Some(chance) = day.precipitation_chance {
        let chance = format!("{chance}%");
        text(&BODY_BOLD, &chance, right, first_line, Align::Right, BLUE);
    }
    if let Some(amount) = format_precipitation(day, units) {
        text(&SMALL, &amount, right, second_line, Align::Right, BLUE);
    }
}

/// Where the low goes: lined up between rows, unless the high is very wide.
fn low_left(high: &str) -> i32 {
    TEXT_LEFT + (text_width(&TITLE_BOLD, high) + 5).max(42)
}

/// Formats wind with the direction it comes from, e.g. `NW 12 mph`.
fn format_wind(wind: Wind, units: Units) -> String {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let point = (f64::from(wind.from_degrees.rem_euclid(360)) / 45.0).round() as usize;
    let unit = match units {
        Units::Imperial => "mph",
        Units::Metric => "km/h",
    };
    format!("{} {} {unit}", POINTS[point % POINTS.len()], wind.speed)
}

/// Formats the depth of snow on snowy days and of rain on others, unless it
/// would round to nothing.
fn format_precipitation(day: &DailyForecast, units: Units) -> Option<String> {
    let snowy = day.condition == Condition::Snow;
    let amount = if snowy {
        day.snowfall
    } else {
        day.precipitation
    };
    match units {
        Units::Imperial => (amount >= 0.05).then(|| format!("{amount:.1} in")),
        Units::Metric => {
            let unit = if snowy { "cm" } else { "mm" };
            (amount >= 0.5).then(|| format!("{:.0} {unit}", amount.round()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::text_width;
    use jiff::civil::date;

    fn day(condition: Condition, precipitation: f64, snowfall: f64) -> DailyForecast {
        DailyForecast {
            date: date(2026, 12, 22),
            high: 40,
            low: 30,
            condition,
            precipitation_chance: Some(50),
            precipitation,
            snowfall,
            wind: None,
        }
    }

    #[test]
    fn formats_wind_directions() {
        let format = |from_degrees| {
            let wind = Wind {
                speed: 12,
                from_degrees,
            };
            format_wind(wind, Units::Imperial)
        };
        assert_eq!(format(0), "N 12 mph");
        assert_eq!(format(22), "N 12 mph");
        assert_eq!(format(23), "NE 12 mph");
        assert_eq!(format(285), "W 12 mph");
        assert_eq!(format(359), "N 12 mph");
    }

    #[test]
    fn formats_rain_or_snow() {
        let imperial = |day| format_precipitation(&day, Units::Imperial);
        let metric = |day| format_precipitation(&day, Units::Metric);
        assert_eq!(imperial(day(Condition::Rain, 2.97, 0.0)).unwrap(), "3.0 in");
        assert_eq!(imperial(day(Condition::Rain, 0.04, 0.0)), None);
        assert_eq!(imperial(day(Condition::Snow, 0.6, 4.2)).unwrap(), "4.2 in");
        assert_eq!(metric(day(Condition::Rain, 12.4, 0.0)).unwrap(), "12 mm");
        assert_eq!(metric(day(Condition::Snow, 3.0, 8.0)).unwrap(), "8 cm");
    }

    #[test]
    fn wide_values_do_not_overlap() {
        let right = 240 - MARGIN;
        for (high, low) in [("8°", "-18°"), ("-10°", "-20°"), ("108°", "88°")] {
            let low_right = low_left(high) + text_width(&TITLE, low);
            assert!(
                low_right + 3 <= right - text_width(&BODY_BOLD, "100%"),
                "{high}"
            );
        }
        for (wind, amount) in [("NW 100 mph", "12.5 in"), ("NW 100 km/h", "120 mm")] {
            let gap = right - text_width(&SMALL, amount) - TEXT_LEFT - text_width(&SMALL, wind);
            assert!(gap >= 0, "{wind} {amount}: {gap}");
        }
        assert!(MARGIN + text_width(&BODY_BOLD, "Today") + 2 < 60);
        let degree = text_width(&HUGE_DEGREE, "°");
        for current in ["108", "-28"] {
            assert!(
                TEXT_LEFT + text_width(&HUGE, current) + degree <= 240,
                "{current}"
            );
        }
    }
}
