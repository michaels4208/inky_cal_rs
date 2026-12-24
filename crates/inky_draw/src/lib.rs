//! Draws provided image data on a Pimoroni Inky Impression 7.3" (Spectra 6).
//!
//! Build a [`Frame`] on any machine, then send it to the display with
//! `Panel::open` and [`Panel::show`] on the Raspberry Pi.
//!
//! This is a port of the `inky_e673` module of Pimoroni's Python driver
//! (<https://github.com/pimoroni/inky>). Its license is in `LICENSE-PIMORONI`.

mod color;
mod frame;
#[cfg(target_os = "linux")]
mod linux;
mod panel;

pub use color::{Color, Rgb};
pub use frame::{Dither, Frame, HEIGHT, ImageSizeError, WIDTH};
#[cfg(target_os = "linux")]
pub use linux::LinuxBus;
pub use panel::{Bus, Panel};
