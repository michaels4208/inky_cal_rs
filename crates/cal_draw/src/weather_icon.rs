use embedded_graphics::{
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle, Rectangle, Triangle},
};

use crate::{
    canvas::{BLACK, BLUE, Canvas, Ink, WHITE, YELLOW},
    model::Condition,
};

/// Draws an icon in a square of `size` pixels.
pub fn draw(canvas: &mut Canvas, condition: Condition, top_left: Point, size: i32) {
    let mut icon = Icon {
        canvas,
        top_left,
        size,
    };
    match condition {
        Condition::Clear => icon.sun(32, 32, 14),
        Condition::PartlyCloudy => {
            icon.sun(24, 22, 10);
            icon.cloud(8);
        }
        Condition::Cloudy => icon.cloud(0),
        Condition::Fog => {
            icon.cloud(-8);
            for (y, inset) in [(48, 6), (55, 12), (62, 6)] {
                icon.line((inset, y), (64 - inset, y), 3, BLACK);
            }
        }
        Condition::Rain => {
            icon.cloud(-8);
            for x in [18, 32, 46] {
                icon.line((x + 3, 47), (x - 3, 61), 4, BLUE);
            }
        }
        Condition::Thunderstorm => {
            icon.cloud(-8);
            icon.bolt();
        }
        Condition::Snow => {
            icon.cloud(-8);
            for x in [16, 32, 48] {
                icon.line((x - 5, 54), (x + 5, 54), 2, BLUE);
                icon.line((x - 3, 49), (x + 3, 59), 2, BLUE);
                icon.line((x + 3, 49), (x - 3, 59), 2, BLUE);
            }
        }
    }
}

/// Draws in a 64 x 64 coordinate space, scaled to the icon's size.
struct Icon<'a> {
    canvas: &'a mut Canvas,
    top_left: Point,
    size: i32,
}

impl Icon<'_> {
    fn scale(&self, length: i32) -> i32 {
        (length * self.size + 32).div_euclid(64)
    }

    fn at(&self, (x, y): (i32, i32)) -> Point {
        self.top_left + Point::new(self.scale(x), self.scale(y))
    }

    fn outline(&self) -> i32 {
        self.scale(3).max(1)
    }

    fn line(&mut self, from: (i32, i32), to: (i32, i32), width: i32, color: Ink) {
        let style = PrimitiveStyle::with_stroke(color, self.scale(width).max(1) as u32);
        let line = Line::new(self.at(from), self.at(to));
        self.canvas.paint(&line.into_styled(style));
    }

    /// Fills a circle whose radius is grown by `grow` real pixels.
    fn disc(&mut self, center: (i32, i32), radius: i32, grow: i32, color: Ink) {
        let diameter = 2 * (self.scale(radius) + grow) + 1;
        let circle = Circle::with_center(self.at(center), diameter as u32);
        self.canvas
            .paint(&circle.into_styled(PrimitiveStyle::with_fill(color)));
    }

    fn sun(&mut self, x: i32, y: i32, radius: i32) {
        // Unit vectors in hundredths, for eight rays.
        let (near, far) = (radius + 6, radius + 13);
        for (dx, dy) in [
            (100, 0),
            (71, 71),
            (0, 100),
            (-71, 71),
            (-100, 0),
            (-71, -71),
            (0, -100),
            (71, -71),
        ] {
            let ray = |distance: i32| (x + dx * distance / 100, y + dy * distance / 100);
            self.line(ray(near), ray(far), 4, BLACK);
        }
        self.disc((x, y), radius, self.outline(), BLACK);
        self.disc((x, y), radius, 0, YELLOW);
    }

    fn cloud(&mut self, dy: i32) {
        // A larger black shape under a white one leaves an even outline.
        for (grow, color) in [(self.outline(), BLACK), (0, WHITE)] {
            self.disc((18, 38 + dy), 10, grow, color);
            self.disc((32, 28 + dy), 14, grow, color);
            self.disc((47, 37 + dy), 11, grow, color);
            let margin = Point::new(0, grow);
            let base = Rectangle::with_corners(
                self.at((18, 34 + dy)) - margin,
                self.at((47, 48 + dy)) + margin,
            );
            self.canvas.fill(base, color);
        }
    }

    fn bolt(&mut self) {
        for triangle in [
            [(35, 38), (24, 53), (35, 53)],
            [(30, 49), (41, 49), (28, 64)],
        ] {
            let [a, b, c] = triangle.map(|point| self.at(point));
            self.canvas
                .paint(&Triangle::new(a, b, c).into_styled(PrimitiveStyle::with_fill(YELLOW)));
        }
        let edge = [
            (35, 38),
            (24, 53),
            (32, 53),
            (28, 64),
            (41, 49),
            (33, 49),
            (35, 38),
        ];
        for pair in edge.windows(2) {
            self.line(pair[0], pair[1], 1, BLACK);
        }
    }
}
