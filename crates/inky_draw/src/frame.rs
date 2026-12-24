use std::{error, fmt};

use crate::color::{Color, Rgb};

/// Display width in pixels.
pub const WIDTH: usize = 800;
/// Display height in pixels.
pub const HEIGHT: usize = 480;

/// How to approximate colors the panel has no ink for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dither {
    /// Use the nearest ink. Keeps text and line art crisp.
    None,
    /// Spread the error over neighboring pixels. Best for photos and gradients.
    #[default]
    FloydSteinberg,
}

/// The RGB data passed to [`Frame::from_rgb`] was not [`WIDTH`] x [`HEIGHT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageSizeError {
    pub actual_bytes: usize,
}

impl fmt::Display for ImageSizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "expected {} bytes of RGB data ({WIDTH}x{HEIGHT}), got {}",
            WIDTH * HEIGHT * 3,
            self.actual_bytes
        )
    }
}

impl error::Error for ImageSizeError {}

/// A full-screen image in the panel's own colors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pixels: Vec<Color>,
}

impl Frame {
    /// Creates a frame filled with one color.
    pub fn new(fill: Color) -> Self {
        Self {
            pixels: vec![fill; WIDTH * HEIGHT],
        }
    }

    /// Converts packed 8-bit RGB rows into panel colors.
    ///
    /// `saturation` (0.0 to 1.0) sets the palette that `rgb` is matched against,
    /// from idealized colors to the real ink colors. Pimoroni's default is 0.5.
    pub fn from_rgb(rgb: &[u8], saturation: f64, dither: Dither) -> Result<Self, ImageSizeError> {
        if rgb.len() != WIDTH * HEIGHT * 3 {
            return Err(ImageSizeError {
                actual_bytes: rgb.len(),
            });
        }
        let saturation = saturation.clamp(0.0, 1.0);
        let palette = Color::ALL.map(|color| (color, color.blended_rgb(saturation)));

        // Errors in sixteenths, with a spare cell at each end of the row.
        let mut errors = vec![[0i32; 3]; WIDTH + 2];
        let mut next_errors = errors.clone();
        let mut pixels = Vec::with_capacity(WIDTH * HEIGHT);

        for row in rgb.as_chunks::<{ WIDTH * 3 }>().0 {
            for (x, source) in row.as_chunks::<3>().0.iter().enumerate() {
                let wanted: [i32; 3] = std::array::from_fn(|c| {
                    (i32::from(source[c]) + errors[x + 1][c] / 16).clamp(0, 255)
                });
                let (color, actual) = nearest(&palette, wanted);
                pixels.push(color);

                if dither == Dither::FloydSteinberg {
                    for c in 0..3 {
                        let error = wanted[c] - i32::from(actual[c]);
                        errors[x + 2][c] += error * 7;
                        next_errors[x][c] += error * 3;
                        next_errors[x + 1][c] += error * 5;
                        next_errors[x + 2][c] += error;
                    }
                }
            }
            std::mem::swap(&mut errors, &mut next_errors);
            next_errors.fill([0; 3]);
        }
        Ok(Self { pixels })
    }

    /// Returns the color at `(x, y)`, or `None` outside the display.
    pub fn get(&self, x: usize, y: usize) -> Option<Color> {
        (x < WIDTH && y < HEIGHT).then(|| self.pixels[y * WIDTH + x])
    }

    /// Sets the color at `(x, y)`. Pixels outside the display are ignored.
    pub fn set(&mut self, x: usize, y: usize, color: Color) {
        if x < WIDTH && y < HEIGHT {
            self.pixels[y * WIDTH + x] = color;
        }
    }

    /// Iterates over the pixels, row by row from the top left.
    pub fn pixels(&self) -> impl Iterator<Item = Color> + '_ {
        self.pixels.iter().copied()
    }

    /// Renders the frame as packed RGB rows, roughly as it looks on the panel.
    pub fn to_simulated_rgb(&self) -> Vec<u8> {
        self.pixels().flat_map(Color::ink_rgb).collect()
    }

    /// Packs the frame for the panel: two pixels per byte, left pixel high.
    pub(crate) fn pack(&self) -> Vec<u8> {
        self.pixels
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| pair[0].code() << 4 | pair[1].code())
            .collect()
    }
}

fn nearest(palette: &[(Color, Rgb); 6], wanted: [i32; 3]) -> (Color, Rgb) {
    let distance =
        |rgb: &Rgb| -> i32 { (0..3).map(|c| (wanted[c] - i32::from(rgb[c])).pow(2)).sum() };
    let mut best = palette[0];
    for candidate in &palette[1..] {
        if distance(&candidate.1) < distance(&best.1) {
            best = *candidate;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_native_codes_two_per_byte() {
        let mut frame = Frame::new(Color::White);
        for (x, color) in Color::ALL.into_iter().enumerate() {
            frame.set(x, 0, color);
        }
        let packed = frame.pack();
        assert_eq!(packed.len(), 192_000);
        assert_eq!(packed[..4], [0x01, 0x23, 0x56, 0x11]);
    }

    #[test]
    fn ideal_colors_stay_solid_when_dithered() {
        for color in Color::ALL {
            let rgb = color.ideal_rgb().repeat(WIDTH * HEIGHT);
            let frame = Frame::from_rgb(&rgb, 0.5, Dither::FloydSteinberg).unwrap();
            assert_eq!(frame, Frame::new(color), "{color:?}");
        }
    }

    #[test]
    fn dithering_preserves_average_brightness() {
        let rgb = vec![128; WIDTH * HEIGHT * 3];
        let frame = Frame::from_rgb(&rgb, 0.0, Dither::FloydSteinberg).unwrap();
        for c in 0..3 {
            let sum: usize = frame
                .pixels
                .iter()
                .map(|p| usize::from(p.ideal_rgb()[c]))
                .sum();
            let mean = sum / (WIDTH * HEIGHT);
            assert!((126..=130).contains(&mean), "channel {c} mean {mean}");
        }
        let flat = Frame::from_rgb(&rgb, 0.0, Dither::None).unwrap();
        assert!(flat.pixels.iter().all(|p| *p == flat.pixels[0]));
    }

    #[test]
    fn rejects_wrong_image_size() {
        let result = Frame::from_rgb(&[0; 3], 0.5, Dither::None);
        assert_eq!(result, Err(ImageSizeError { actual_bytes: 3 }));
    }

    #[test]
    fn ignores_out_of_bounds_pixels() {
        let mut frame = Frame::new(Color::White);
        frame.set(WIDTH, 0, Color::Red);
        frame.set(0, HEIGHT, Color::Red);
        assert_eq!(frame, Frame::new(Color::White));
        assert_eq!(frame.get(WIDTH, 0), None);
    }
}
