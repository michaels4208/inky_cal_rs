use std::convert::Infallible;

use embedded_graphics::{
    pixelcolor::PixelColor,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
};
use inky_draw::{Color, Frame, HEIGHT, WIDTH};
use jiff::civil::{Date, DateTime};
use u8g2_fonts::{
    FontRenderer, fonts,
    types::{FontColor, HorizontalAlignment, VerticalPosition},
};

use crate::model::TimeFormat;

/// An [`inky_draw::Color`] that `embedded_graphics` can draw with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink(pub Color);

impl PixelColor for Ink {
    type Raw = ();
}

pub const BLACK: Ink = Ink(Color::Black);
pub const WHITE: Ink = Ink(Color::White);
pub const YELLOW: Ink = Ink(Color::Yellow);
pub const RED: Ink = Ink(Color::Red);
pub const BLUE: Ink = Ink(Color::Blue);

impl Ink {
    /// A text color that is readable on this one.
    pub fn contrast(self) -> Ink {
        match self.0 {
            Color::White | Color::Yellow => BLACK,
            Color::Black | Color::Red | Color::Blue | Color::Green => WHITE,
        }
    }
}

// The `_te` fonts cover Western and Central European letters.
pub static SMALL: FontRenderer = font::<fonts::u8g2_font_helvR10_te>();
pub static SMALL_BOLD: FontRenderer = font::<fonts::u8g2_font_helvB10_te>();
pub static BODY: FontRenderer = font::<fonts::u8g2_font_helvR12_te>();
pub static BODY_BOLD: FontRenderer = font::<fonts::u8g2_font_helvB12_te>();
pub static TITLE: FontRenderer = font::<fonts::u8g2_font_helvR18_te>();
pub static TITLE_BOLD: FontRenderer = font::<fonts::u8g2_font_helvB18_te>();
/// Only has digits and a few symbols, not the degree sign.
pub static HUGE: FontRenderer = font::<fonts::u8g2_font_fub49_tn>();
pub static HUGE_DEGREE: FontRenderer = font::<fonts::u8g2_font_fub42_tf>();

const fn font<F: u8g2_fonts::Font<FontDataType = &'static [u8]>>() -> FontRenderer {
    FontRenderer::new::<F>().with_ignore_unknown_chars(true)
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Draws shapes and text onto a frame. Text is placed by its baseline.
pub struct Canvas {
    frame: Frame,
}

impl Canvas {
    pub fn new() -> Self {
        Self {
            frame: Frame::new(Color::White),
        }
    }

    pub fn into_frame(self) -> Frame {
        self.frame
    }

    pub fn paint(&mut self, item: &impl Drawable<Color = Ink>) {
        let Ok(_) = item.draw(self);
    }

    pub fn fill(&mut self, area: Rectangle, color: Ink) {
        self.paint(&area.into_styled(PrimitiveStyle::with_fill(color)));
    }

    pub fn text(&mut self, font: &FontRenderer, text: &str, at: Point, align: Align, color: Ink) {
        let align = match align {
            Align::Left => HorizontalAlignment::Left,
            Align::Center => HorizontalAlignment::Center,
            Align::Right => HorizontalAlignment::Right,
        };
        // Cannot fail: unknown characters are skipped, and no background is set.
        let _ = font.render_aligned(
            text,
            at,
            VerticalPosition::Baseline,
            align,
            FontColor::Transparent(color),
            self,
        );
    }
}

impl OriginDimensions for Canvas {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for Canvas {
    type Color = Ink;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Infallible>
    where
        I: IntoIterator<Item = Pixel<Ink>>,
    {
        for Pixel(at, Ink(color)) in pixels {
            if let (Ok(x), Ok(y)) = (usize::try_from(at.x), usize::try_from(at.y)) {
                self.frame.set(x, y, color);
            }
        }
        Ok(())
    }
}

pub fn text_width(font: &FontRenderer, text: &str) -> i32 {
    font.get_rendered_dimensions(text, Point::zero(), VerticalPosition::Baseline)
        .map_or(0, |dimensions| dimensions.advance.x)
}

/// Replaces common typographic characters that the fonts lack, and drops emoji
/// and other unsupported characters along with the gaps they leave.
pub fn clean(text: &str) -> String {
    let replaced: String = text
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2010}'..='\u{2015}' => '-',
            c if c.is_whitespace() => ' ',
            c => c,
        })
        .collect::<String>()
        .replace('\u{2026}', "...")
        .chars()
        .filter(|&c| c == ' ' || text_width(&BODY, c.encode_utf8(&mut [0; 4])) > 0)
        .collect();
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Shortens text to fit `width` pixels, ending it with `suffix` if it was cut.
pub fn fit(font: &FontRenderer, text: &str, width: i32, suffix: &str) -> String {
    if text_width(font, text) <= width {
        return text.to_owned();
    }
    let mut text = text.to_owned();
    while text.pop().is_some() {
        let candidate = format!("{}{suffix}", text.trim_end());
        if text_width(font, &candidate) <= width {
            return candidate;
        }
    }
    String::new()
}

/// Splits text into at most `max_lines` lines of `width` pixels, between words
/// where possible. Text that does not fit on the last line is cut.
pub fn wrap(font: &FontRenderer, text: &str, width: i32, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text;
    while lines.len() + 1 < max_lines && text_width(font, rest) > width {
        let end = rest
            .match_indices(' ')
            .map(|(space, _)| space)
            .take_while(|&space| text_width(font, &rest[..space]) <= width)
            .last()
            // The first word is too long, so split it.
            .unwrap_or_else(|| fit(font, rest, width, "").len());
        if end == 0 {
            break;
        }
        lines.push(rest[..end].to_owned());
        rest = rest[end..].trim_start();
    }
    lines.push(fit(font, rest, width, ""));
    lines
}

/// Formats a time compactly, e.g. `9a`, `2:30p` or `14:30`.
pub fn format_time(time: DateTime, format: TimeFormat) -> String {
    let (hour, minute) = (time.hour(), time.minute());
    match format {
        TimeFormat::TwentyFourHour => format!("{hour}:{minute:02}"),
        TimeFormat::TwelveHour => {
            let suffix = if hour < 12 { 'a' } else { 'p' };
            let hour = (hour + 11) % 12 + 1;
            if minute == 0 {
                format!("{hour}{suffix}")
            } else {
                format!("{hour}:{minute:02}{suffix}")
            }
        }
    }
}

pub fn format_date(date: Date, format: &str) -> String {
    date.strftime(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn formats_times() {
        let at = |hour, minute| date(2026, 1, 1).at(hour, minute, 0, 0);
        let twelve = |time| format_time(time, TimeFormat::TwelveHour);
        assert_eq!(twelve(at(0, 0)), "12a");
        assert_eq!(twelve(at(9, 5)), "9:05a");
        assert_eq!(twelve(at(12, 30)), "12:30p");
        assert_eq!(twelve(at(23, 0)), "11p");
        assert_eq!(format_time(at(9, 5), TimeFormat::TwentyFourHour), "9:05");
    }

    #[test]
    fn cleans_unsupported_characters() {
        assert_eq!(clean("🎂 Mia’s  party…"), "Mia's party...");
        assert_eq!(clean("Café Łódź"), "Café Łódź");
    }

    #[test]
    fn wraps_between_words() {
        let wrap = |text, lines| wrap(&BODY, text, 90, lines);
        assert_eq!(wrap("Short", 2), ["Short"]);
        assert_eq!(wrap("Dinner with friends", 2), ["Dinner with", "friends"]);
        assert_eq!(wrap("Dinner with friends", 1).len(), 1);
        let split = wrap("Donaudampfschifffahrt", 3);
        assert!(split.len() > 1 && split.concat() == "Donaudampfschifffahrt");
        assert_eq!(wrap("Łódźłódźłódźłódźłódź", 2).len(), 2);
    }

    #[test]
    fn shortens_text_to_fit() {
        assert_eq!(fit(&BODY, "Short", 200, "..."), "Short");
        let cut = fit(&BODY, "A very long event title", 80, "...");
        assert!(cut.ends_with("...") && text_width(&BODY, &cut) <= 80);
    }
}
