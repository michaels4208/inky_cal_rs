use embedded_graphics::{
    prelude::*,
    primitives::{Line, PrimitiveStyle, Rectangle},
};
use jiff::{ToSpan, civil::Date};
use u8g2_fonts::FontRenderer;

use crate::{
    canvas::{
        Align, BLACK, BODY, BODY_BOLD, Canvas, Ink, RED, SMALL, SMALL_BOLD, WHITE, clean,
        format_date, format_time, wrap,
    },
    model::{Calendar, Event, GridRange, Options, When},
};

const DAYS: usize = 7;
const WEEKDAY_ROW: i32 = 24;
const DATE_ROW: i32 = 20;
const EVENT_ROW: i32 = 15;

/// Indexes into the sorted events for one day, by row. An event takes one row per
/// line of text. Rows can be empty next to bars that span several days.
type DayRows = Vec<Option<usize>>;

pub fn draw(canvas: &mut Canvas, calendar: &Calendar, area: Rectangle) {
    let today = calendar.now.date();
    let (first_day, weeks) = visible_weeks(today, &calendar.options);

    let mut events: Vec<&Event> = calendar.events.iter().collect();
    events.sort_by_key(|event| event.when.sort_key());

    let left = area.top_left.x;
    let width = area.size.width as i32;
    let height = area.size.height as i32;
    let column_x = |column: usize| left + column as i32 * width / DAYS as i32;
    let row_y = |week: usize| WEEKDAY_ROW + week as i32 * (height - WEEKDAY_ROW) / weeks as i32;

    canvas.fill(
        Rectangle::new(
            area.top_left,
            Size::new(area.size.width, WEEKDAY_ROW as u32),
        ),
        BLACK,
    );
    for column in 0..DAYS {
        let center = (column_x(column) + column_x(column + 1)) / 2;
        let name = format_date(add_days(first_day, column), "%a");
        canvas.text(
            &BODY_BOLD,
            &name,
            Point::new(center, 17),
            Align::Center,
            WHITE,
        );
    }

    let line = PrimitiveStyle::with_stroke(BLACK, 1);
    for week in 1..weeks {
        let y = row_y(week);
        canvas
            .paint(&Line::new(Point::new(left, y), Point::new(left + width, y)).into_styled(line));
    }
    for column in 0..DAYS {
        let x = column_x(column);
        canvas.paint(&Line::new(Point::new(x, 0), Point::new(x, height)).into_styled(line));
    }

    for week in 0..weeks {
        let week_start = add_days(first_day, week * DAYS);
        let (top, bottom) = (row_y(week), row_y(week + 1));
        for column in 0..DAYS {
            let date = add_days(week_start, column);
            let cell = Rectangle::with_corners(
                Point::new(column_x(column), top),
                Point::new(column_x(column + 1), bottom),
            );
            draw_date(canvas, calendar, date, cell);
        }
        draw_events(
            canvas,
            calendar,
            &events,
            week_start,
            &column_x,
            top + DATE_ROW,
            bottom,
        );
    }
}

/// The first day shown and the number of weeks.
fn visible_weeks(today: Date, options: &Options) -> (Date, usize) {
    let start_of_week = |date: Date| {
        date.saturating_sub(i64::from(date.weekday().since(options.week_start)).days())
    };
    match options.grid {
        GridRange::Month => {
            let first = start_of_week(today.first_of_month());
            let last = today.last_of_month();
            let weeks = (0..)
                .take_while(|week| add_days(first, week * DAYS) <= last)
                .count();
            (first, weeks)
        }
        GridRange::Weeks(weeks) => (start_of_week(today), usize::from(weeks.clamp(1, 6))),
    }
}

pub fn visible_days(today: Date, options: &Options) -> (Date, Date) {
    let (first, weeks) = visible_weeks(today, options);
    (first, add_days(first, weeks * DAYS - 1))
}

fn draw_date(canvas: &mut Canvas, calendar: &Calendar, date: Date, cell: Rectangle) {
    let today = calendar.now.date();
    let label = if date.day() == 1 {
        format_date(date, "%b %-d")
    } else {
        date.day().to_string()
    };
    let top_right = cell.top_left + Point::new(cell.size.width as i32 - 1, 0);
    let mut color = BLACK;
    if date == today {
        canvas.fill(
            Rectangle::new(
                cell.top_left + Point::new(1, 1),
                Size::new(cell.size.width - 2, DATE_ROW as u32 - 2),
            ),
            RED,
        );
        color = WHITE;
    }
    // Days outside the current month are not bold.
    let in_month = date.first_of_month() == today.first_of_month();
    let font = if in_month { &BODY_BOLD } else { &BODY };
    canvas.text(
        font,
        &label,
        top_right + Point::new(-4, 15),
        Align::Right,
        color,
    );
}

fn draw_events(
    canvas: &mut Canvas,
    calendar: &Calendar,
    events: &[&Event],
    week_start: Date,
    column_x: &dyn Fn(usize) -> i32,
    top: i32,
    bottom: i32,
) {
    let capacity = ((bottom - top) / EVENT_ROW).max(1) as usize;
    let max_lines = usize::from(calendar.options.event_lines.max(1));
    let lines_wanted = |column: usize, index: usize| {
        let (font, text) = label(events[index], &calendar.options);
        let width = text_space(column_x(column), column_x(column + 1));
        wrap(font, &text, width, max_lines).len()
    };
    let mut days = arrange_week(events, week_start, capacity, lines_wanted);

    // Where a day overflows, its last row says how many events are hidden.
    for (column, rows) in days.iter_mut().enumerate() {
        if rows.len() > capacity {
            let hidden = rows.drain(capacity - 1..).flatten().count();
            let at = Point::new(
                column_x(column) + 4,
                top + (capacity as i32 - 1) * EVENT_ROW + 11,
            );
            canvas.text(
                &SMALL_BOLD,
                &format!("+{hidden} more"),
                at,
                Align::Left,
                BLACK,
            );
        }
    }

    for row in 0..capacity {
        let y = top + row as i32 * EVENT_ROW;
        let at = |column: usize| days[column].get(row).copied().flatten();
        let mut column = 0;
        while column < DAYS {
            let Some(index) = at(column) else {
                column += 1;
                continue;
            };
            let first = column;
            while column < DAYS && at(column) == Some(index) {
                column += 1;
            }
            // The other rows of an event are drawn along with its first.
            if row > 0 && days[first][row - 1] == Some(index) {
                continue;
            }
            let lines = days[first][row..]
                .iter()
                .take_while(|&&other| other == Some(index))
                .count();
            let (left, right) = (column_x(first), column_x(column));
            draw_event(canvas, calendar, events[index], left, right, y, lines);
        }
    }
}

/// The font and text that show an event.
fn label(event: &Event, options: &Options) -> (&'static FontRenderer, String) {
    let title = clean(&event.title);
    match (event.when.bar(), event.when) {
        (None, When::Timed { start, .. }) => {
            let time = format_time(start, options.time_format);
            (&SMALL, format!("{time} {title}"))
        }
        _ => (&SMALL_BOLD, title),
    }
}

/// The width available for the text of an event between these edges.
fn text_space(left: i32, right: i32) -> i32 {
    right - left - 8
}

fn draw_event(
    canvas: &mut Canvas,
    calendar: &Calendar,
    event: &Event,
    left: i32,
    right: i32,
    y: i32,
    lines: usize,
) {
    let color = Ink(event.color);
    let height = (lines as i32 * EVENT_ROW - 1) as u32;
    let (text_x, text_color) = if event.when.bar().is_none() {
        canvas.fill(
            Rectangle::new(Point::new(left + 2, y), Size::new(3, height)),
            color,
        );
        (left + 7, BLACK)
    } else {
        let bar = Rectangle::new(
            Point::new(left + 2, y),
            Size::new((right - left - 3) as u32, height),
        );
        canvas.fill(bar, color);
        if color == WHITE {
            canvas.paint(&bar.into_styled(PrimitiveStyle::with_stroke(BLACK, 1)));
        }
        (left + 5, color.contrast())
    };

    let (font, text) = label(event, &calendar.options);
    let mut baseline = y + 11;
    for line in wrap(font, &text, text_space(left, right), lines) {
        canvas.text(
            font,
            &line,
            Point::new(text_x, baseline),
            Align::Left,
            text_color,
        );
        baseline += EVENT_ROW;
    }
}

/// Assigns the (sorted) events of one week to rows. A bar that spans several days
/// keeps the same row on all of them, and the other events go around it in order.
/// Of those, long ones get more lines as long as everything still fits into
/// `capacity` rows: first a second line each, earliest first, then a third, etc.
/// `lines_wanted` takes a column and an event index.
fn arrange_week(
    events: &[&Event],
    week_start: Date,
    capacity: usize,
    lines_wanted: impl Fn(usize, usize) -> usize,
) -> [DayRows; DAYS] {
    let mut days: [DayRows; DAYS] = Default::default();
    let dates: [Date; DAYS] = std::array::from_fn(|column| add_days(week_start, column));

    for (index, event) in events.iter().enumerate() {
        let (first, last) = days_covered(event.when);
        if first == last {
            continue;
        }
        let columns: Vec<usize> = (0..DAYS)
            .filter(|&column| (first..=last).contains(&dates[column]))
            .collect();
        let is_free = |row: usize| {
            columns
                .iter()
                .all(|&column| days[column].get(row).is_none_or(Option::is_none))
        };
        let row = (0..).find(|&row| is_free(row)).unwrap_or(0);
        for column in columns {
            place(&mut days[column], row, index);
        }
    }

    for (column, rows) in days.iter_mut().enumerate() {
        let bars = std::mem::take(rows);
        let mut single_day: Vec<(usize, usize)> = events
            .iter()
            .enumerate()
            .filter(|(_, event)| days_covered(event.when) == (dates[column], dates[column]))
            .map(|(index, _)| (index, 1))
            .collect();
        *rows = fill_around(&bars, &single_day);
        let wanted: Vec<usize> = single_day
            .iter()
            .map(|&(index, _)| lines_wanted(column, index))
            .collect();
        for lines in 2..=wanted.iter().copied().max().unwrap_or(1) {
            for i in 0..single_day.len() {
                // Skip events that did not get the line before this one.
                if wanted[i] < lines || single_day[i].1 != lines - 1 {
                    continue;
                }
                single_day[i].1 = lines;
                let taller = fill_around(&bars, &single_day);
                if taller.len() <= capacity {
                    *rows = taller;
                } else {
                    single_day[i].1 = lines - 1;
                }
            }
        }
    }
    days
}

/// The first and last day that an event is shown on.
fn days_covered(when: When) -> (Date, Date) {
    match (when.bar(), when) {
        (Some(days), _) => days,
        (None, When::Timed { start, .. }) => (start.date(), start.date()),
        (None, When::AllDay { first, last }) => (first, last),
    }
}

/// Adds events, given as indexes and numbers of rows, to the free rows of a day.
/// They stay in order, and each one's rows stay together.
fn fill_around(bars: &DayRows, events: &[(usize, usize)]) -> DayRows {
    let mut rows = bars.clone();
    let mut next = 0;
    for &(index, height) in events {
        while (next..next + height).any(|row| bars.get(row).is_some_and(Option::is_some)) {
            next += 1;
        }
        for row in next..next + height {
            place(&mut rows, row, index);
        }
        next += height;
    }
    rows
}

fn place(rows: &mut DayRows, row: usize, index: usize) {
    if rows.len() <= row {
        rows.resize(row + 1, None);
    }
    rows[row] = Some(index);
}

fn add_days(date: Date, days: usize) -> Date {
    date.saturating_add((days as i64).days())
}

#[cfg(test)]
mod tests {
    use super::*;
    use inky_draw::Color;
    use jiff::civil::{Weekday, date};

    fn event(when: When) -> Event {
        Event {
            title: "Event".into(),
            when,
            color: Color::Blue,
        }
    }

    #[test]
    fn month_covers_whole_weeks() {
        let weeks = |today, week_start| {
            let options = Options {
                week_start,
                ..Options::default()
            };
            visible_weeks(today, &options)
        };
        // February 2026 starts on a Sunday and is exactly four weeks long.
        let february = date(2026, 2, 14);
        assert_eq!(weeks(february, Weekday::Sunday), (date(2026, 2, 1), 4));
        assert_eq!(weeks(february, Weekday::Monday), (date(2026, 1, 26), 5));
        let august = date(2026, 8, 31);
        assert_eq!(weeks(august, Weekday::Sunday), (date(2026, 7, 26), 6));
    }

    #[test]
    fn rolling_weeks_start_with_this_week() {
        let options = Options {
            grid: GridRange::Weeks(4),
            ..Options::default()
        };
        let today = date(2026, 12, 22);
        assert_eq!(visible_weeks(today, &options), (date(2026, 12, 20), 4));
    }

    #[test]
    fn bars_keep_their_row_and_timed_events_fill_gaps() {
        let sunday = date(2026, 12, 20);
        let all_day = |first, last| {
            event(When::AllDay {
                first: date(2026, 12, first),
                last: date(2026, 12, last),
            })
        };
        let start = date(2026, 12, 23).at(9, 0, 0, 0);
        let timed = event(When::Timed {
            start,
            end: start.saturating_add(1.hour()),
        });
        let events = [all_day(18, 21), all_day(21, 23), timed];
        let days = arrange_week(&events.iter().collect::<Vec<_>>(), sunday, 5, |_, _| 1);
        assert_eq!(days[0], [Some(0)]);
        assert_eq!(days[1], [Some(0), Some(1)]);
        assert_eq!(days[2], [None, Some(1)]);
        assert_eq!(days[3], [Some(2), Some(1)]);
        assert!(days[4].is_empty());
    }

    #[test]
    fn single_day_events_get_two_lines_if_there_is_room() {
        let sunday = date(2026, 12, 20);
        let all_day = |first, last| {
            event(When::AllDay {
                first: date(2026, 12, first),
                last: date(2026, 12, last),
            })
        };
        let timed = |hour| {
            let start = date(2026, 12, 21).at(hour, 0, 0, 0);
            event(When::Timed {
                start,
                end: start.saturating_add(1.hour()),
            })
        };
        // On Monday (column 1), the bar from Sunday is in the second row.
        let events = [all_day(19, 20), all_day(20, 21), timed(9), timed(12)];
        let events: Vec<_> = events.iter().collect();
        let monday = |capacity, long: &[usize]| {
            let [_, monday, ..] = arrange_week(&events, sunday, capacity, |_, index| {
                1 + usize::from(long.contains(&index))
            });
            monday
        };
        let (bar, nine, noon) = (Some(1), Some(2), Some(3));
        assert_eq!(monday(5, &[]), [nine, bar, noon]);
        assert_eq!(monday(4, &[3]), [nine, bar, noon, noon]);
        assert_eq!(monday(3, &[3]), [nine, bar, noon]);
        // The first event only has room for two lines below the bar.
        assert_eq!(monday(5, &[2, 3]), [None, bar, nine, nine, noon]);
        assert_eq!(monday(6, &[2, 3]), [None, bar, nine, nine, noon, noon]);
        // Bars that span several days never get two lines.
        assert_eq!(monday(6, &[1]), [nine, bar, noon]);

        let one_day_bar = all_day(22, 22);
        let days = arrange_week(&[&one_day_bar], sunday, 5, |_, _| 2);
        assert_eq!(days[2], [Some(0), Some(0)]);
    }

    #[test]
    fn every_event_gets_a_second_line_before_any_gets_a_third() {
        let day = date(2026, 12, 20);
        let events = [9, 12].map(|hour| {
            let start = day.at(hour, 0, 0, 0);
            event(When::Timed {
                start,
                end: start.saturating_add(1.hour()),
            })
        });
        let sunday = |capacity| {
            let [sunday, ..] =
                arrange_week(&events.iter().collect::<Vec<_>>(), day, capacity, |_, _| 3);
            sunday
        };
        let (nine, noon) = (Some(0), Some(1));
        assert_eq!(sunday(3), [nine, nine, noon]);
        assert_eq!(sunday(4), [nine, nine, noon, noon]);
        assert_eq!(sunday(5), [nine, nine, nine, noon, noon]);
        assert_eq!(sunday(9), [nine, nine, nine, noon, noon, noon]);
    }

    #[test]
    fn long_timed_events_become_bars() {
        let start = date(2026, 12, 21).at(18, 0, 0, 0);
        let bar = |end| When::Timed { start, end }.bar();
        assert_eq!(bar(date(2026, 12, 22).at(2, 0, 0, 0)), None);
        assert_eq!(
            bar(date(2026, 12, 24).at(0, 0, 0, 0)),
            Some((date(2026, 12, 21), date(2026, 12, 23)))
        );
    }
}
