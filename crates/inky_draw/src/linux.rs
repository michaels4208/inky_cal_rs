use std::{io, io::Write, path::PathBuf, thread, time::Duration};

use gpiocdev::{
    Request,
    chip::{Chip, chips},
    line::{Bias, Value},
};
use spidev::{SpiModeFlags, Spidev, SpidevOptions};

use crate::panel::{Bus, Panel};

// Header pins, by BCM number.
const CS: u32 = 8;
const BUSY: u32 = 17;
const DC: u32 = 22;
const RESET: u32 = 27;

const SPI_DEVICE: &str = "/dev/spidev0.0";
const SPI_HZ: u32 = 10_000_000;
/// The kernel's default limit for a single spidev transfer.
const SPI_CHUNK: usize = 4096;

/// The SPI and GPIO connection to a panel on the Raspberry Pi header.
pub struct LinuxBus {
    spi: Spidev,
    gpio: Request,
}

impl LinuxBus {
    /// Opens the panel's SPI device and GPIO lines.
    ///
    /// SPI must be enabled, and `dtoverlay=spi0-0cs` set in
    /// `/boot/firmware/config.txt` so that the kernel does not claim GPIO 8.
    pub fn open() -> io::Result<Self> {
        let chip = header_chip()?;
        let gpio = Request::builder()
            .on_chip(chip)
            .with_consumer("inky")
            .with_line(CS)
            .as_output(Value::Active)
            .with_bias(Bias::Disabled)
            .with_line(DC)
            .as_output(Value::Inactive)
            .with_bias(Bias::Disabled)
            .with_line(RESET)
            .as_output(Value::Active)
            .with_bias(Bias::Disabled)
            .with_line(BUSY)
            .as_input()
            .with_bias(Bias::PullUp)
            .request()
            .map_err(|e| {
                io::Error::other(format!(
                    "could not claim the display's GPIO lines \
                     (is dtoverlay=spi0-0cs set in config.txt?): {e}"
                ))
            })?;

        let mut spi = Spidev::open(SPI_DEVICE).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("could not open {SPI_DEVICE} (is SPI enabled?): {e}"),
            )
        })?;
        spi.configure(
            &SpidevOptions::new()
                .bits_per_word(8)
                .max_speed_hz(SPI_HZ)
                .mode(SpiModeFlags::SPI_MODE_0)
                .build(),
        )?;
        Ok(Self { spi, gpio })
    }

    fn set(&self, line: u32, value: Value) -> io::Result<()> {
        self.gpio.set_value(line, value).map_err(io::Error::other)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        for chunk in bytes.chunks(SPI_CHUNK) {
            self.spi.write_all(chunk)?;
        }
        Ok(())
    }
}

impl Panel<LinuxBus> {
    /// Opens the panel attached to this Raspberry Pi. See [`LinuxBus::open`].
    pub fn open() -> io::Result<Self> {
        Ok(Self::new(LinuxBus::open()?))
    }
}

impl Bus for LinuxBus {
    fn command(&mut self, command: u8, data: &[u8]) -> io::Result<()> {
        self.set(CS, Value::Inactive)?;
        self.set(DC, Value::Inactive)?;
        self.write(&[command])?;
        if !data.is_empty() {
            self.set(DC, Value::Active)?;
            self.write(data)?;
        }
        self.set(CS, Value::Active)?;
        self.set(DC, Value::Inactive)
    }

    fn set_reset(&mut self, asserted: bool) -> io::Result<()> {
        // The reset line is active low.
        let value = if asserted {
            Value::Inactive
        } else {
            Value::Active
        };
        self.set(RESET, value)
    }

    fn is_busy(&mut self) -> io::Result<bool> {
        // The panel pulls the line low while busy.
        let value = self.gpio.value(BUSY).map_err(io::Error::other)?;
        Ok(value == Value::Inactive)
    }

    fn sleep(&mut self, duration: Duration) {
        thread::sleep(duration);
    }
}

/// Finds the GPIO chip wired to the 40-pin header. Its number varies by model.
fn header_chip() -> io::Result<PathBuf> {
    for path in chips().map_err(io::Error::other)? {
        let info = Chip::from_path(&path)
            .and_then(|chip| chip.info())
            .map_err(io::Error::other)?;
        if matches!(
            info.label.as_str(),
            "pinctrl-bcm2835" | "pinctrl-bcm2711" | "pinctrl-rp1"
        ) {
            return Ok(path);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no Raspberry Pi GPIO header found",
    ))
}
