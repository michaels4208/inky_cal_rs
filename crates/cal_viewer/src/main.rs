//! Previews calendar layouts on the dev machine, using a simulated display with
//! the same resolution and color gamut as the Inky panel.

mod sample;
mod test_pattern;

use std::{
    error::Error,
    path::{Path, PathBuf},
};

use cal_data::{Config, LiveData};
use cal_draw::{GridRange, Options, TimeFormat};
use clap::Parser;
use inky_draw::{Color, Dither, Frame, HEIGHT, WIDTH};
use jiff::{
    ToSpan,
    civil::{DateTime, Weekday},
};
use minifb::{Key, KeyRepeat, Window, WindowOptions};

/// Number of weeks shown when G switches to the rolling view.
const DEFAULT_WEEKS: u8 = 4;

/// Preview a calendar as it would look on the Inky display.
///
/// Shows a sample calendar unless given --calendars, an image or --test-pattern.
///
/// Keys: C switches between ink and ideal colors, and Esc quits. For the
/// calendar, Left/Right change the day and G switches between the month and
/// rolling weeks. For images, D toggles dithering and Up/Down change the
/// saturation.
#[derive(Parser)]
struct Args {
    /// PNG or JPEG to show instead of the calendar, exactly 800x480.
    image: Option<PathBuf>,

    /// Show a test pattern instead of the calendar.
    #[arg(long, conflicts_with = "image")]
    test_pattern: bool,

    /// Show the calendars and weather set in this file, not sample data. See
    /// calendars.example.toml.
    #[arg(long, value_name = "TOML", conflicts_with_all = ["image", "test_pattern"])]
    calendars: Option<PathBuf>,

    /// Local date and time to draw the calendar for, e.g. 2026-12-22T09:00.
    /// Defaults to the current time.
    #[arg(long)]
    now: Option<DateTime>,

    /// Show this many weeks from the current one, instead of the month.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=6))]
    weeks: Option<u8>,

    /// Start weeks on Monday instead of Sunday.
    #[arg(long)]
    monday: bool,

    /// Use 24-hour times.
    #[arg(long = "24h")]
    twenty_four_hour: bool,

    /// Allow this many lines of text for an event, where its day has room.
    #[arg(long, value_name = "LINES", value_parser = clap::value_parser!(u8).range(1..=6))]
    event_lines: Option<u8>,

    /// Write the simulated display to this PNG instead of opening a window.
    #[arg(long, value_name = "PNG")]
    save: Option<PathBuf>,

    /// Palette to match image colors against, from 0 (ideal) to 1 (real inks).
    #[arg(long, default_value_t = 0.5, value_parser = parse_saturation)]
    saturation: f64,

    /// Use the nearest ink for each image pixel instead of dithering.
    #[arg(long)]
    no_dither: bool,

    /// Show idealized colors instead of how the inks really look.
    #[arg(long)]
    ideal: bool,
}

fn parse_saturation(text: &str) -> Result<f64, String> {
    match text.parse() {
        Ok(value) if (0.0..=1.0).contains(&value) => Ok(value),
        _ => Err("must be a number from 0 to 1".into()),
    }
}

/// What to show, with the settings that affect how it is drawn.
#[derive(Clone, PartialEq)]
enum Source {
    Calendar {
        now: DateTime,
        options: Options,
        /// Downloaded data, or `None` for sample data.
        live: Option<LiveData>,
    },
    Image {
        rgb: Vec<u8>,
        saturation: f64,
        dither: bool,
    },
}

impl Source {
    fn from_args(args: &Args) -> Result<Self, Box<dyn Error>> {
        let image = match &args.image {
            Some(path) => Some(load_image(path)?),
            None => args.test_pattern.then(test_pattern::rgb),
        };
        if let Some(rgb) = image {
            return Ok(Source::Image {
                rgb,
                saturation: args.saturation,
                dither: !args.no_dither,
            });
        }
        let (mut options, live) = match &args.calendars {
            Some(path) => {
                let config = Config::read(path)?;
                let data = config.fetch()?;
                if let Some(error) = &data.weather_error {
                    eprintln!("Showing no weather: {error}");
                }
                (config.options(), Some(data))
            }
            None => (Options::default(), None),
        };
        // Command-line options take priority over the file.
        if let Some(weeks) = args.weeks {
            options.grid = GridRange::Weeks(weeks);
        }
        if args.monday {
            options.week_start = Weekday::Monday;
        }
        if args.twenty_four_hour {
            options.time_format = TimeFormat::TwentyFourHour;
        }
        if let Some(lines) = args.event_lines {
            options.event_lines = lines;
        }
        let now = args.now.map_or_else(cal_data::local_now, Ok)?;
        Ok(Source::Calendar { now, options, live })
    }

    fn frame(&self) -> Result<Frame, Box<dyn Error>> {
        Ok(match self {
            Source::Calendar { now, options, live } => {
                let calendar = match live {
                    Some(data) => cal_data::calendar(data, *now, *options)?,
                    None => sample::calendar(*now, *options),
                };
                cal_draw::draw(&calendar)
            }
            Source::Image {
                rgb,
                saturation,
                dither,
            } => {
                let dither = if *dither {
                    Dither::FloydSteinberg
                } else {
                    Dither::None
                };
                Frame::from_rgb(rgb, *saturation, dither)?
            }
        })
    }

    fn title(&self) -> String {
        match self {
            Source::Calendar { now, .. } => now.strftime("%a %Y-%m-%d %H:%M").to_string(),
            Source::Image {
                saturation, dither, ..
            } => {
                let dither = if *dither { "on" } else { "off" };
                format!("dither {dither} | saturation {saturation:.1}")
            }
        }
    }

    /// Applies any keys pressed in the window. Returns whether anything changed.
    fn handle_keys(&mut self, window: &Window) -> bool {
        let pressed = |key| window.is_key_pressed(key, KeyRepeat::Yes);
        let step = |up, down| i8::from(pressed(up)) - i8::from(pressed(down));
        match self {
            Source::Calendar { now, options, .. } => {
                let days = step(Key::Right, Key::Left);
                *now = now.saturating_add(i64::from(days).days());
                let toggle_grid = window.is_key_pressed(Key::G, KeyRepeat::No);
                if toggle_grid {
                    options.grid = match options.grid {
                        GridRange::Month => GridRange::Weeks(DEFAULT_WEEKS),
                        GridRange::Weeks(_) => GridRange::Month,
                    };
                }
                days != 0 || toggle_grid
            }
            Source::Image {
                saturation, dither, ..
            } => {
                let change = step(Key::Up, Key::Down);
                *saturation = (*saturation + f64::from(change) * 0.1).clamp(0.0, 1.0);
                let toggle_dither = window.is_key_pressed(Key::D, KeyRepeat::No);
                *dither ^= toggle_dither;
                change != 0 || toggle_dither
            }
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();
    let source = Source::from_args(&args)?;

    if let Some(path) = &args.save {
        image::save_buffer(
            path,
            &displayed_rgb(&source.frame()?, args.ideal),
            WIDTH as u32,
            HEIGHT as u32,
            image::ColorType::Rgb8,
        )?;
        return Ok(());
    }
    run_window(source, args.ideal)
}

fn load_image(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    let image = image::open(path)
        .map_err(|e| format!("could not open {}: {e}", path.display()))?
        .into_rgb8();
    if image.dimensions() != (WIDTH as u32, HEIGHT as u32) {
        let (width, height) = image.dimensions();
        return Err(format!(
            "{} is {width}x{height}, but the display is {WIDTH}x{HEIGHT}",
            path.display()
        )
        .into());
    }
    Ok(image.into_raw())
}

fn run_window(mut source: Source, mut ideal: bool) -> Result<(), Box<dyn Error>> {
    let mut window = Window::new("Inky preview", WIDTH, HEIGHT, WindowOptions::default())?;
    window.set_target_fps(30);
    let mut buffer = Vec::new();
    let mut changed = true;

    while window.is_open() && !window.is_key_down(Key::Escape) {
        if changed {
            buffer = to_window_pixels(&displayed_rgb(&source.frame()?, ideal));
            let colors = if ideal { "ideal" } else { "ink" };
            window.set_title(&format!(
                "Inky preview | {} | {colors} colors",
                source.title()
            ));
        }
        window.update_with_buffer(&buffer, WIDTH, HEIGHT)?;

        changed = source.handle_keys(&window);
        if window.is_key_pressed(Key::C, KeyRepeat::No) {
            ideal = !ideal;
            changed = true;
        }
    }
    Ok(())
}

/// Renders a frame as packed RGB rows, in ink or idealized colors.
fn displayed_rgb(frame: &Frame, ideal: bool) -> Vec<u8> {
    if ideal {
        frame.pixels().flat_map(Color::ideal_rgb).collect()
    } else {
        frame.to_simulated_rgb()
    }
}

/// Converts packed RGB to the `0x00RRGGBB` pixels the window expects.
fn to_window_pixels(rgb: &[u8]) -> Vec<u32> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|&[r, g, b]| u32::from_be_bytes([0, r, g, b]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use std::collections::HashSet;

    #[test]
    fn shows_only_colors_the_panel_can_make() {
        let source = Source::Image {
            rgb: test_pattern::rgb(),
            saturation: 0.5,
            dither: true,
        };
        let frame = source.frame().unwrap();
        let colors = |ideal| -> HashSet<[u8; 3]> {
            let rgb = displayed_rgb(&frame, ideal);
            rgb.as_chunks::<3>().0.iter().copied().collect()
        };
        assert_eq!(colors(false), Color::ALL.map(Color::ink_rgb).into());
        assert_eq!(colors(true), Color::ALL.map(Color::ideal_rgb).into());
    }

    /// Checks that nothing panics. Split by grid so that the tests run in parallel.
    fn draw_every_day_of_a_year(grid: GridRange) {
        let options = Options {
            grid,
            ..Options::default()
        };
        for offset in 0..366 {
            let now = date(2027, 1, 1).at(9, 0, 0, 0);
            let now = now.saturating_add(i64::from(offset).days());
            cal_draw::draw(&sample::calendar(now, options));
        }
    }

    #[test]
    fn draws_every_month_grid() {
        draw_every_day_of_a_year(GridRange::Month);
    }

    #[test]
    fn draws_every_one_week_grid() {
        draw_every_day_of_a_year(GridRange::Weeks(1));
    }

    #[test]
    fn draws_every_six_week_grid() {
        draw_every_day_of_a_year(GridRange::Weeks(6));
    }

    #[test]
    fn packs_window_pixels() {
        assert_eq!(
            to_window_pixels(&[1, 2, 3, 255, 0, 0]),
            [0x010203, 0xFF0000]
        );
    }

    #[test]
    fn rejects_out_of_range_saturation() {
        assert_eq!(parse_saturation("0.3"), Ok(0.3));
        assert!(parse_saturation("1.5").is_err());
        assert!(parse_saturation("NaN").is_err());
    }
}
