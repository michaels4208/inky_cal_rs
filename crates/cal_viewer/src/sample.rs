use cal_draw::{
    Calendar, Color, Condition, CurrentWeather, DailyForecast, Event, Options, Units, Weather,
    When, Wind,
};
use jiff::{ToSpan, civil::DateTime};

/// Makes up events and weather around `now`, including awkward cases such as
/// overlapping multi-day events, busy days, and long or accented titles.
pub fn calendar(now: DateTime, options: Options) -> Calendar {
    let today = now.date();
    let day = |offset: i64| today.saturating_add(offset.days());
    let all_day = |title: &str, first, last, color| Event {
        title: title.into(),
        when: When::AllDay {
            first: day(first),
            last: day(last),
        },
        color,
    };
    let timed = |title: &str, offset, hour, minute, minutes: i64, color| {
        let start = day(offset).at(hour, minute, 0, 0);
        Event {
            title: title.into(),
            when: When::Timed {
                start,
                end: start.saturating_add(minutes.minutes()),
            },
            color,
        }
    };

    let mut events = vec![
        all_day("School break", -1, 9, Color::Green),
        all_day("Grandma visiting", 2, 5, Color::Red),
        all_day("Recycling", 1, 1, Color::Yellow),
        all_day("Mia\u{2019}s birthday \u{1F382}", 6, 6, Color::Yellow),
        timed("Dentist", 0, 9, 30, 45, Color::Blue),
        timed("Lunch with Zoë", 0, 12, 0, 60, Color::Red),
        timed(
            "Quarterly planning review with the whole team",
            0,
            15,
            0,
            60,
            Color::Blue,
        ),
        timed("Piano lesson", 1, 16, 30, 30, Color::Red),
        timed("Grocery pickup", 3, 10, 0, 30, Color::Blue),
        timed("Dinner at Café Łódź", 3, 18, 30, 120, Color::Red),
        timed("Movie night", 3, 20, 45, 120, Color::Black),
        timed("Call the plumber", 3, 8, 15, 15, Color::Blue),
        timed("Book club", 3, 19, 0, 90, Color::Green),
        timed("Cabin weekend", 11, 17, 0, 60 * 45, Color::Blue),
    ];
    for week in -4..=4 {
        events.push(timed("Team standup", week * 7 - 2, 9, 0, 15, Color::Blue));
        events.push(timed("Yoga", week * 7 + 1, 18, 0, 60, Color::Green));
    }

    // Vary the weather by date, so that changing the day shows every icon.
    let condition = |offset: i64| {
        let index = i64::from(day(offset).day_of_year()) + offset * 2;
        Condition::ALL[index.rem_euclid(Condition::ALL.len() as i64) as usize]
    };
    // High, low, chance and amount of rain or snow, wind speed and direction.
    let daily = [
        (41, 28, 10, 0.0, 7, 247),
        (38, 25, 55, 0.2, 18, 143),
        (29, 14, 100, 12.5, 31, 315),
        (8, -10, 85, 3.4, 22, 330),
        (45, 33, 0, 0.0, 16, 225),
        (72, 58, 25, 0.0, 9, 180),
        (104, 79, 30, 0.6, 10, 90),
    ];
    let forecast = |(offset, (high, low, chance, amount, speed, from_degrees))| DailyForecast {
        date: day(offset),
        high,
        low,
        condition: condition(offset),
        precipitation_chance: Some(chance),
        precipitation: amount,
        snowfall: amount,
        wind: Some(Wind {
            speed,
            from_degrees,
        }),
    };
    let weather = Weather {
        units: Units::Imperial,
        current: CurrentWeather {
            temperature: 36,
            feels_like: 29,
            condition: condition(0),
            wind: Wind {
                speed: 6,
                from_degrees: 285,
            },
        },
        daily: (0..).zip(daily).map(forecast).collect(),
    };

    Calendar {
        now,
        events,
        weather: Some(weather),
        options,
    }
}
