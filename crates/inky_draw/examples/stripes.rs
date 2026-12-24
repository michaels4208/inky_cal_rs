//! Shows the six ink colors as vertical stripes. Run it on the Raspberry Pi to
//! check the wiring and the driver.

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    use inky_draw::{Color, Frame, HEIGHT, Panel, WIDTH};

    let mut frame = Frame::new(Color::White);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            frame.set(x, y, Color::ALL[x * Color::ALL.len() / WIDTH]);
        }
    }
    Panel::open()?.show(&frame)
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This example needs a Raspberry Pi with the display attached.");
}
