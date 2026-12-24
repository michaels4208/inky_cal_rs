use inky_draw::{Color, HEIGHT, WIDTH};

const SWATCHES_END: usize = 160;
const HUES_END: usize = 320;
const GRAYS_END: usize = 400;

/// Builds an RGB image with, from top to bottom: the six inks, a hue sweep
/// fading to white, a gray ramp, and line patterns 1 to 6 pixels wide.
pub fn rgb() -> Vec<u8> {
    let mut out = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let section = x * 6 / WIDTH;
            out.extend(if y < SWATCHES_END {
                Color::ALL[section].ideal_rgb()
            } else if y < HUES_END {
                let fade = (y - SWATCHES_END) as f32 / (HUES_END - SWATCHES_END) as f32;
                hue(x as f32 / WIDTH as f32).map(|c| ((c + (1.0 - c) * fade) * 255.0) as u8)
            } else if y < GRAYS_END {
                [(x * 255 / (WIDTH - 1)) as u8; 3]
            } else if (x / (section + 1)).is_multiple_of(2) {
                [0; 3]
            } else {
                [255; 3]
            });
        }
    }
    out
}

/// A fully saturated color, for `position` from 0.0 to 1.0 around the wheel.
fn hue(position: f32) -> [f32; 3] {
    [0.0, 4.0, 2.0].map(|offset| {
        let distance = ((position * 6.0 + offset) % 6.0 - 3.0).abs();
        (distance - 1.0).clamp(0.0, 1.0)
    })
}
