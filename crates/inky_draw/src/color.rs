/// An 8-bit-per-channel RGB color.
pub type Rgb = [u8; 3];

/// The six inks of a Spectra 6 panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    Black,
    White,
    Yellow,
    Red,
    Blue,
    Green,
}

impl Color {
    pub const ALL: [Color; 6] = [
        Color::Black,
        Color::White,
        Color::Yellow,
        Color::Red,
        Color::Blue,
        Color::Green,
    ];

    /// The panel's native code for this color. The panel does not use code 4.
    pub(crate) fn code(self) -> u8 {
        match self {
            Color::Black => 0,
            Color::White => 1,
            Color::Yellow => 2,
            Color::Red => 3,
            Color::Blue => 5,
            Color::Green => 6,
        }
    }

    /// The idealized color this ink stands for, e.g. pure red.
    pub fn ideal_rgb(self) -> Rgb {
        match self {
            Color::Black => [0, 0, 0],
            Color::White => [255, 255, 255],
            Color::Yellow => [255, 255, 0],
            Color::Red => [255, 0, 0],
            Color::Blue => [0, 0, 255],
            Color::Green => [0, 255, 0],
        }
    }

    /// Approximately how the ink looks on the panel (Pimoroni's "saturated"
    /// palette). Use this to simulate the display.
    pub fn ink_rgb(self) -> Rgb {
        match self {
            Color::Black => [0, 0, 0],
            Color::White => [161, 164, 165],
            Color::Yellow => [208, 190, 71],
            Color::Red => [156, 72, 75],
            Color::Blue => [61, 59, 94],
            Color::Green => [58, 91, 70],
        }
    }

    /// Mixes the ideal color (`saturation` 0.0) with the ink color (1.0).
    pub(crate) fn blended_rgb(self, saturation: f64) -> Rgb {
        let (ink, ideal) = (self.ink_rgb(), self.ideal_rgb());
        std::array::from_fn(|i| {
            (f64::from(ink[i]) * saturation + f64::from(ideal[i]) * (1.0 - saturation)) as u8
        })
    }
}
