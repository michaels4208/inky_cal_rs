//! Lays out and renders calendar events and weather into an [`inky_draw::Frame`].
//!
//! This crate does no networking or hardware access, so the same output can go
//! to a real panel or to `cal_viewer`. It defines its own input types, which
//! keeps it independent of where events and weather come from.

mod canvas;
mod grid;
mod model;
mod weather;
mod weather_icon;

pub use inky_draw::{Color, Frame};
pub use model::{
    Calendar, Condition, CurrentWeather, DailyForecast, Event, GridRange, Options, TimeFormat,
    Units, Weather, When, Wind,
};

use std::ops::RangeInclusive;

use canvas::Canvas;
use embedded_graphics::{prelude::*, primitives::Rectangle};
use inky_draw::{HEIGHT, WIDTH};
use jiff::civil::Date;

const WEATHER_WIDTH: u32 = 240;

/// Draws a full screen: weather on the left, and a calendar grid on the right.
/// Without weather, the grid takes the full width.
pub fn draw(calendar: &Calendar) -> Frame {
    let mut canvas = Canvas::new();
    let (width, height) = (WIDTH as u32, HEIGHT as u32);
    let mut grid_left = 0;
    if let Some(weather) = &calendar.weather {
        let area = Rectangle::new(Point::zero(), Size::new(WEATHER_WIDTH, height));
        weather::draw(&mut canvas, weather, calendar.now.date(), area);
        grid_left = WEATHER_WIDTH;
    }
    grid::draw(
        &mut canvas,
        calendar,
        Rectangle::new(
            Point::new(grid_left as i32, 0),
            Size::new(width - grid_left, height),
        ),
    );
    canvas.into_frame()
}

/// The days that [`draw()`] would show events for.
pub fn visible_days(today: Date, options: &Options) -> RangeInclusive<Date> {
    let (first, last) = grid::visible_days(today, options);
    first..=last
}
